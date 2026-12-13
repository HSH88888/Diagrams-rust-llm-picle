package com.hsh.diagrambrain

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import java.io.Closeable
import java.io.File
import java.net.ServerSocket
import java.net.Socket
import java.util.Collections
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit

/**
 * v2.0.1 — 리다이렉트(302 → 다른 호스트 → 206 이어받기)를 진짜 HTTP 로 시험한다.
 *
 * 허깅페이스가 하는 일을 그대로 흉내 낸다:
 *   1) `localhost:PORT/hf/...?download=true` → **302**, `Location: /bridge/...`
 *   2) `/bridge/...` → **307**, `Location: http://127.0.0.1:PORT/cdn/...`  (호스트가 바뀐다)
 *   3) `/cdn/...` → `Range: bytes=N-` 이면 **206 + Content-Range**, 아니면 **200**
 *
 * 예전 코드(`instanceFollowRedirects = true`)는 이 사슬에서 Range 를 잃거나 302 를
 * 그대로 받아 멈췄다. 지금은 `HttpFetch` 가 직접 따라가며 매 연결마다 Range 를 붙인다.
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class ModelDownloadRedirectTest {

    private val payload: ByteArray = ByteArray(300_000) { (it * 7 % 251).toByte() }

    /* ── 작은 HTTP 서버 (JDK 만 쓴다) ─────────────────────────────── */

    private class MiniResp(
        val code: Int,
        val body: ByteArray = ByteArray(0),
        val headers: Map<String, String> = emptyMap(),
        val reason: String = if (code == 200) "OK" else if (code == 206) "Partial Content" else "X",
    )

    private class MiniHttpServer(private val handler: (String, Map<String, String>) -> MiniResp) : Closeable {
        private val server = ServerSocket(0)
        val port: Int = server.localPort
        /** 서버가 실제로 본 요청 (경로 → Range 헤더) */
        val seen: MutableList<Pair<String, String?>> = Collections.synchronizedList(mutableListOf())

        init {
            Thread {
                while (!server.isClosed) {
                    val s: Socket = try {
                        server.accept()
                    } catch (t: Throwable) {
                        break
                    }
                    runCatching { serve(s) }
                }
            }.also { it.isDaemon = true; it.start() }
        }

        private fun serve(sock: Socket) = sock.use { s ->
            val input = s.getInputStream().bufferedReader()
            val line = input.readLine() ?: return
            val headers = mutableMapOf<String, String>()
            while (true) {
                val h = input.readLine() ?: break
                if (h.isEmpty()) break
                val i = h.indexOf(':')
                if (i > 0) headers[h.substring(0, i).trim().lowercase()] = h.substring(i + 1).trim()
            }
            val path = line.split(' ').getOrNull(1) ?: "/"
            seen.add(path to headers["range"])
            val r = handler(path, headers)
            val out = s.getOutputStream()
            val head = StringBuilder("HTTP/1.1 ${r.code} ${r.reason}\r\n")
            r.headers.forEach { (k, v) -> head.append("$k: $v\r\n") }
            head.append("Content-Length: ${r.body.size}\r\n")
            head.append("Connection: close\r\n\r\n")
            out.write(head.toString().toByteArray())
            out.write(r.body)
            out.flush()
        }

        override fun close() {
            runCatching { server.close() }
        }
    }

    private fun rangeReply(range: String?, data: ByteArray): MiniResp {
        val start = range?.removePrefix("bytes=")?.substringBefore('-')?.toLongOrNull() ?: 0L
        if (range == null) return MiniResp(200, data)
        if (start >= data.size) {
            return MiniResp(416, headers = mapOf("Content-Range" to "bytes */${data.size}"))
        }
        val slice = data.copyOfRange(start.toInt(), data.size)
        return MiniResp(
            206,
            slice,
            mapOf("Content-Range" to "bytes $start-${data.size - 1}/${data.size}"),
        )
    }

    /** 경로 사슬을 실제 포트로 채운 서버를 만든다. */
    private fun startServer(): MiniHttpServer {
        var real: MiniHttpServer? = null
        val s = MiniHttpServer { path, headers ->
            when {
                path.startsWith("/hf/") -> MiniResp(
                    302,
                    headers = mapOf("Location" to "/bridge/Qwen3.5-4B-Q4_K_M.gguf?download=true"),
                )
                path.startsWith("/bridge/") -> {
                    val p = real!!.port
                    MiniResp(
                        307,
                        headers = mapOf("Location" to "http://127.0.0.1:$p/cdn/Qwen3.5-4B-Q4_K_M.gguf"),
                    )
                }
                path.startsWith("/cdn/") -> rangeReply(headers["range"], payload)
                else -> MiniResp(404)
            }
        }
        real = s
        return s
    }

    private fun plan(url: String, bytes: Long, resume: Long) = ModelPlan(
        bytes,
        listOf(ModelFile("part.gguf", url, bytes, resume, "", "test")),
    )

    private fun runDownload(
        dir: File,
        url: String,
        bytes: Long,
        resume: Long,
        timeoutSec: Long = 20,
    ): Triple<String?, DmOutcome?, List<DownloadProgress>> {
        val done = CountDownLatch(1)
        val progress = Collections.synchronizedList(mutableListOf<DownloadProgress>())
        var msg: String? = null
        var outcome: DmOutcome? = null
        val d = ModelDownloader(
            dir.absolutePath,
            onProgress = { progress.add(it) },
            onDone = { m, o -> msg = m; outcome = o; done.countDown() },
        )
        d.start(plan(url, bytes, resume))
        assertTrue("받기가 끝나지 않았습니다", done.await(timeoutSec, TimeUnit.SECONDS))
        return Triple(msg, outcome, progress)
    }

    /* ── 시험 ─────────────────────────────────────────────────────── */

    /**
     * 진짜 허깅페이스에 대고 같은 사슬을 확인한다(네트워크가 필요해 기본으로는 건너뛴다).
     *   DG_NET_TEST=1 ./gradlew :app:testDebugUnitTest --tests '*real_huggingface*'
     */
    @Test
    fun real_huggingface_redirect_chain_keeps_range() {
        org.junit.Assume.assumeTrue(System.getenv("DG_NET_TEST") == "1")
        val url = "https://huggingface.co/unsloth/Qwen3.5-4B-GGUF/resolve/" +
            "e87f176479d0855a907a41277aca2f8ee7a09523/Qwen3.5-4B-Q4_K_M.gguf?download=true"
        val r = HttpFetch.open(url, 1_048_576)
        try {
            assertTrue("예상밖 코드: ${r.code}", r.code == 206 || r.code == 200)
            assertTrue("호스트 사슬: ${r.chain}", r.chain.size >= 2)
            assertTrue("호스트 사슬: ${r.chain}", r.chain.first().contains("huggingface.co"))
            val buf = ByteArray(64 * 1024)
            val n = r.conn.inputStream.use { it.read(buf) }
            assertTrue("바이트를 읽지 못했습니다", n > 0)
            println("REAL HF chain=${r.chain} code=${r.code} read=$n")
        } finally {
            runCatching { r.conn.disconnect() }
        }
    }

    @Test
    fun follows_302_then_307_across_hosts_and_keeps_range() {
        val server = startServer()
        val dir = File.createTempFile("dgdl", "").let { it.delete(); it.mkdirs(); it }
        try {
            // 300,000 바이트 중 100,000 을 이미 받아 둔 상태(이어받기)
            val have = 100_000
            File(dir, "part.gguf").writeBytes(payload.copyOfRange(0, have))

            val (msg, outcome, progress) = runDownload(
                dir,
                "http://localhost:${server.port}/hf/Qwen3.5-4B-GGUF/resolve/x/part.gguf?download=true",
                payload.size.toLong(),
                have.toLong(),
            )

            // 파일은 온전해야 한다(이어받기가 처음부터 덮어쓰지 않았다)
            assertTrue(
                "받은 파일이 원본과 다릅니다 (${File(dir, "part.gguf").length()}바이트)",
                File(dir, "part.gguf").readBytes().contentEquals(payload),
            )
            // 302·307 을 실제로 지나갔다
            val paths = server.seen.map { it.first }
            assertTrue("302 를 지나지 않았습니다: $paths", paths.any { it.startsWith("/hf/") })
            assertTrue("307(다른 호스트) 를 지나지 않았습니다: $paths", paths.any { it.startsWith("/bridge/") })
            assertTrue("CDN 주소까지 가지 않았습니다: $paths", paths.any { it.startsWith("/cdn/") })
            // CDN 에는 Range 가 **다시** 붙어야 한다 (리다이렉트 뒤 헤더를 잃지 않았다)
            val cdnRange = server.seen.firstOrNull { it.first.startsWith("/cdn/") }?.second
            assertEquals("bytes=$have-", cdnRange)
            // 진행률이 실제 바이트로 올라간다
            val live = progress.filter { it.running && it.total == payload.size.toLong() }
            assertTrue("진행 알림이 없습니다", live.isNotEmpty())
            assertEquals(payload.size.toLong(), live.last().bytes)
            assertEquals(100f, live.last().pct, 0.01f)
            // 오류 문구가 아니어야 한다(검증 실패는 이 시험과 무관)
            assertFalse("받기 실패 문구가 나왔습니다: $msg", msg?.contains("받기 실패") == true)
            assertFalse("받기 오류 문구가 나왔습니다: $msg", msg?.contains("받기 중 오류") == true)
            assertNotNull(outcome)
        } finally {
            server.close()
            dir.deleteRecursively()
        }
    }

    @Test
    fun server_ignoring_range_restarts_from_zero() {
        // Range 를 무시하고 늘 200 으로 처음부터 주는 서버
        val server = MiniHttpServer { _, _ -> MiniResp(200, payload) }
        val dir = File.createTempFile("dgdl", "").let { it.delete(); it.mkdirs(); it }
        try {
            File(dir, "part.gguf").writeBytes(ByteArray(50_000) { 9 })
            val (msg, _, _) = runDownload(
                dir,
                "http://localhost:${server.port}/cdn/part.gguf",
                payload.size.toLong(),
                50_000L,
            )
            assertTrue(
                "200 으로 답했는데 처음부터 다시 쓰지 않았습니다 (${File(dir, "part.gguf").length()}바이트)",
                File(dir, "part.gguf").readBytes().contentEquals(payload),
            )
            assertFalse(msg?.contains("받기 실패") == true)
        } finally {
            server.close()
            dir.deleteRecursively()
        }
    }

    @Test
    fun http_error_is_reported_with_code_and_host_chain() {
        val server = MiniHttpServer { path, _ ->
            if (path.startsWith("/hf/")) {
                MiniResp(302, headers = mapOf("Location" to "/cdn/denied"))
            } else {
                MiniResp(403, "denied".toByteArray())
            }
        }
        val dir = File.createTempFile("dgdl", "").let { it.delete(); it.mkdirs(); it }
        try {
            val (msg, outcome, _) = runDownload(dir, "http://localhost:${server.port}/hf/x.gguf", 10L, 0L)
            assertEquals(DmOutcome.FAILED, outcome)
            assertNotNull(msg)
            assertTrue("HTTP 코드가 없습니다: $msg", msg!!.contains("HTTP 403"))
            assertTrue("거친 호스트가 없습니다: $msg", msg.contains("localhost"))
        } finally {
            server.close()
            dir.deleteRecursively()
        }
    }

    @Test
    fun progress_line_survives_failure_and_carries_megabytes() {
        // 실패해도 문구가 남는다(예전 창은 running=false 가 되면 지웠다)
        val fail = DownloadProgress(false, "a", 0, 100, "받기 실패: HTTP 302 — 서버가 거절 · a", outcome = DmOutcome.FAILED)
        assertNotNull(downloadText(fail))
        assertTrue(downloadText(fail)!!.contains("HTTP 302"))
        assertEquals(DmTone.BAD, downloadTone(fail))

        val run = DownloadProgress(true, "a", 512L * 1024 * 1024, 1024L * 1024 * 1024, "받는 중 a", bps = 4L * 1024 * 1024)
        assertTrue(downloadText(run)!!.contains("512/1024MB"))
        assertTrue(downloadText(run)!!.contains("50%"))
        assertTrue(downloadText(run)!!.contains("MB/s"))
        assertEquals(DmTone.RUNNING, downloadTone(run))

        val ok = DownloadProgress(false, "", 100, 100, "모델 준비 완료 — 두 파일 모두 검증되었습니다", outcome = DmOutcome.COMPLETE)
        assertEquals(DmTone.OK, downloadTone(ok))

        val cancel = DownloadProgress(false, "a", 10, 100, "취소했습니다", outcome = DmOutcome.CANCELED)
        assertEquals(DmTone.NEUTRAL, downloadTone(cancel))
        assertNull(downloadText(DownloadProgress(true, "", 0, 0, "")))
    }

    @Test
    fun live_bytes_move_the_active_bar_not_the_other_one() {
        val a = ModelFileState("Qwen.gguf", 1000, 0, "missing", "")
        val b = ModelFileState("mmproj.gguf", 500, 0, "missing", "")
        val dl = DownloadProgress(true, "Qwen.gguf", 400, 1000, "받는 중")
        assertEquals(400L, fileShownHave(a, dl))
        assertEquals(40f, fileShownPct(a, dl), 0.01f)
        // 다른 파일의 막대는 움직이지 않는다
        assertEquals(0L, fileShownHave(b, dl))
        val ms = ModelState(1500, 400, listOf(a, b))
        assertEquals(400L, planHave(ms, dl))
        assertEquals(26.66f, planPct(ms, dl), 0.1f)
        // 끝난 파일은 expected 를 넘지 않는다
        assertEquals(1000L, fileShownHave(a, dl.copy(bytes = 5000)))
        // 진행 알림이 없으면 디스크 값 그대로
        assertEquals(120L, fileShownHave(a.copy(have = 120), null))
    }

    @Test
    fun button_label_follows_state() {
        val ms = ModelState(3413361504, 0, emptyList())
        assertTrue(downloadButtonLabel(null, ms).startsWith("내려받기"))
        assertTrue(downloadButtonLabel(null, ms).contains("3.2GB"))
        assertEquals("취소", downloadButtonLabel(DownloadProgress(true, "", 0, 0, "연결하는 중"), ms))
        assertEquals(
            "다시 시도",
            downloadButtonLabel(DownloadProgress(false, "", 0, 0, "받기 실패: HTTP 302", outcome = DmOutcome.FAILED), ms),
        )
        val done = ModelState(3413361504, 3413361504, emptyList())
        assertEquals("다시 확인", downloadButtonLabel(null, done))
    }
}
