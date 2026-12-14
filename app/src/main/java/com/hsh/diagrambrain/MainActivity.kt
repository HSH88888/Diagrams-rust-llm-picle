package com.hsh.diagrambrain

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.net.Uri
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.compose.setContent
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.detectTransformGestures
import androidx.compose.foundation.gestures.draggable
import androidx.compose.foundation.gestures.rememberDraggableState
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Divider
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.drawscope.drawIntoCanvas
import androidx.compose.ui.graphics.drawscope.withTransform
import androidx.compose.ui.graphics.nativeCanvas
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlin.math.min
import kotlin.math.roundToInt

/** Compose 가 넘겨준 Context 가 테마 래퍼로 감싸져 있어도 액티비티를 찾는다. */
fun android.content.Context.findActivity(): android.app.Activity? {
    var c: android.content.Context? = this
    while (c is android.content.ContextWrapper) {
        if (c is android.app.Activity) return c
        c = c.baseContext
    }
    return c as? android.app.Activity
}

/** 떠 있는 단추·서랍의 색 — 도면 위에 반투명하게 앉는다. */
private val GlassDark = Color(0xD9101828)
private val GlassDeep = Color(0xFF101828)
private val HairLine = Color(0x33FFFFFF)
private val InkWhite = Color(0xF2FFFFFF)
private val InkSoft = Color(0xFFB7C3D8)

/**
 * v2.1.0 — **화면 99% 도면 + 초미니 서랍형**.
 *
 * 예전 화면은 제목·탭(분석·편집 / 자동 재작도)·영역 줄·＋노드·보기 줄·요약 줄·상태 줄이
 * 위아래를 차지해 도면이 가운데 조각만 남았다. 이제는:
 *   · 도면이 화면 전체를 덮는다(확대·이동·탭으로 재생/멈춤).
 *   · 위에는 반투명 단추 세 개(사진 · 카메라 · AI 모델)와 ⛶ 만 떠 있다.
 *   · 아래에는 24dp 짜리 손잡이(▲ 회로 해석)만 있고, 끌어 올리면 서랍이 열린다.
 */
class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val state = AppState(applicationContext)
        state.init()
        setContent {
            DiagramTheme { DiagramApp(state) }
        }
        // 첫 화면에 샘플 계통도를 바로 보여 준다(엔진이 살아 있으면)
        if (NativeBrain.available && NativeBrain.selftest() == 1) {
            state.loadSample(0)
        }
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun DiagramApp(state: AppState) {
    val context = LocalContext.current
    val activity = context.findActivity()
    var samplesOpen by remember { mutableStateOf(false) }
    var modelOpen by remember { mutableStateOf(false) }
    var nodeSheet by remember { mutableStateOf<DiagNode?>(null) }
    var edgeSheet by remember { mutableStateOf<DiagEdge?>(null) }
    var pendingConnect by remember { mutableStateOf<DiagNode?>(null) }

    // 흐름 애니메이션 시계 — 배관을 따라 펄스가 흐른다 (약 60fps)
    LaunchedEffect(state.playing, state.speed) {
        if (!state.playing) return@LaunchedEffect
        var last = System.nanoTime()
        while (true) {
            kotlinx.coroutines.delay(16)
            val now = System.nanoTime()
            state.phase += ((now - last) / 1_000_000_000f) * 0.30f * state.speed
            if (state.phase > 1000f) state.phase = 0f
            last = now
        }
    }

    val pickImage = rememberLauncherForActivityResult(ActivityResultContracts.GetContent()) { uri: Uri? ->
        uri ?: return@rememberLauncherForActivityResult
        val bytes = runCatching { context.contentResolver.openInputStream(uri)?.use { it.readBytes() } }.getOrNull()
        val bmp = bytes?.let { BitmapFactory.decodeByteArray(it, 0, it.size) }
        if (bmp != null) state.loadBitmap(bmp) else state.fail("사진을 읽지 못했습니다")
    }
    val cameraFile = remember { mutableStateOf<java.io.File?>(null) }
    val takePicture = rememberLauncherForActivityResult(ActivityResultContracts.TakePicture()) { ok ->
        if (!ok) return@rememberLauncherForActivityResult
        cameraFile.value?.let { f ->
            val bmp = runCatching { BitmapFactory.decodeFile(f.absolutePath) }.getOrNull()
            if (bmp != null) state.loadBitmap(bmp) else state.fail("사진을 읽지 못했습니다")
        }
    }

    // ⛶ 가로 전체화면 — 열면 폰을 가로로 돌리고 시스템 막대를 숨긴다.
    LaunchedEffect(state.fullscreen) {
        if (state.fullscreen) FullscreenWindow.enter(activity) else FullscreenWindow.exit(activity)
    }
    DisposableEffect(Unit) {
        onDispose { FullscreenWindow.exit(activity) }
    }
    BackHandler(enabled = state.fullscreen) { state.fullscreen = false }

    if (state.fullscreen) {
        FullscreenViewer(state, onClose = { state.fullscreen = false })
        return
    }

    val onCamera = {
        val f = PhotoFile.create(context)
        cameraFile.value = f
        takePicture.launch(PhotoFile.uri(context, f))
    }

    Box(Modifier.fillMaxSize().background(Color(0xFFEFF2F7))) {
        // ── 도면: 화면 전체 ────────────────────────────────────────────
        DiagramCanvas(
            state = state,
            modifier = Modifier.fillMaxSize(),
            onSelect = { node, edge ->
                if (pendingConnect != null && node != null) {
                    val first = pendingConnect
                    if (first != null && first.id != node.id) state.connect(first, node)
                    pendingConnect = null
                } else {
                    state.selectedNode = node
                    state.selectedEdge = edge
                    if (node != null) nodeSheet = node
                    if (edge != null) edgeSheet = edge
                }
            },
        )

        // ── 위: 떠 있는 단추 ───────────────────────────────────────────
        TopControls(
            state = state,
            modifier = Modifier.align(Alignment.TopStart).fillMaxWidth().padding(horizontal = 10.dp, vertical = 8.dp),
            onPick = { pickImage.launch("image/*") },
            onCamera = onCamera,
            onModel = { modelOpen = true },
            onFullscreen = { state.fullscreen = true },
        )

        // 읽는 중 — 작은 알약 하나만 뜬다
        if (state.busy) {
            Surface(
                color = GlassDark,
                shape = RoundedCornerShape(14.dp),
                modifier = Modifier.align(Alignment.TopCenter).padding(top = 60.dp),
            ) {
                Row(
                    Modifier.padding(horizontal = 10.dp, vertical = 5.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    CircularProgressIndicator(Modifier.size(11.dp), strokeWidth = 1.5.dp, color = InkWhite)
                    Spacer(Modifier.width(6.dp))
                    Text("읽는 중…", fontSize = 10.sp, color = InkWhite)
                }
            }
        }

        // ── 오류만 따로 — 눌러서 지운다 ────────────────────────────────
        state.error?.let { msg ->
            Surface(
                onClick = { state.clearError() },
                color = Color(0xF2B42318),
                shape = RoundedCornerShape(12.dp),
                modifier = Modifier
                    .align(Alignment.TopCenter)
                    .padding(start = 12.dp, end = 12.dp, top = 58.dp),
            ) {
                Text(
                    msg,
                    Modifier.padding(horizontal = 11.dp, vertical = 7.dp),
                    fontSize = 10.sp,
                    lineHeight = 14.sp,
                    color = Color.White,
                    maxLines = 4,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }

        // ── 아래: 초미니 서랍 (24dp 손잡이) ────────────────────────────
        BottomDrawer(
            state = state,
            onRead = { state.runOnDeviceVision() },
            onSamples = { samplesOpen = true },
            onModel = { modelOpen = true },
        )
    }

    if (samplesOpen) {
        SampleDialog(
            onDismiss = { samplesOpen = false },
            onPick = { i ->
                state.loadSample(i)
                samplesOpen = false
            },
        )
    }

    if (modelOpen) {
        ModelDialog(state, onDismiss = { modelOpen = false })
    }

    if (nodeSheet != null) {
        ModalBottomSheet(onDismissRequest = { nodeSheet = null; state.selectedNode = null }) {
            val node = nodeSheet ?: return@ModalBottomSheet
            NodeSheet(
                state,
                node,
                onClose = { nodeSheet = null; state.selectedNode = null },
                onStartConnect = { pendingConnect = node; nodeSheet = null; state.selectedNode = null },
            )
        }
    }

    if (edgeSheet != null) {
        ModalBottomSheet(onDismissRequest = { edgeSheet = null; state.selectedEdge = null }) {
            val edge = edgeSheet ?: return@ModalBottomSheet
            EdgeSheet(state, edge, onClose = { edgeSheet = null; state.selectedEdge = null })
        }
    }
}

/* ── 떠 있는 단추 ─────────────────────────────────────────────────── */

/** 반투명 알약 단추 — 도면을 가리지 않게 반투명 바탕에 흰 글자만. */
@Composable
private fun GlassButton(
    text: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    on: Boolean = false,
    dot: Color? = null,
    fontSize: androidx.compose.ui.unit.TextUnit = 12.sp,
) {
    Surface(
        onClick = onClick,
        shape = RoundedCornerShape(16.dp),
        color = if (on) Color(0xE6FFFFFF) else GlassDark,
        modifier = modifier.border(1.dp, HairLine, RoundedCornerShape(16.dp)),
    ) {
        Row(
            Modifier.padding(horizontal = 12.dp, vertical = 7.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            if (dot != null) {
                Box(Modifier.size(7.dp).background(dot, CircleShape))
                Spacer(Modifier.width(6.dp))
            }
            Text(text, fontSize = fontSize, color = if (on) Color(0xFF101828) else InkWhite, maxLines = 1)
        }
    }
}

@Composable
private fun TopControls(
    state: AppState,
    modifier: Modifier = Modifier,
    onPick: () -> Unit,
    onCamera: () -> Unit,
    onModel: () -> Unit,
    onFullscreen: () -> Unit,
) {
    val dot = when {
        state.vlmBusy -> Color(0xFFFFB020)
        state.vlmAvailable && state.modelState?.complete == true -> Color(0xFF3DDC84)
        state.vlmAvailable -> Color(0xFF8FA0B8)
        else -> null
    }
    Row(modifier, verticalAlignment = Alignment.CenterVertically) {
        GlassButton("사진", onPick)
        Spacer(Modifier.width(6.dp))
        GlassButton("카메라", onCamera)
        Spacer(Modifier.width(6.dp))
        GlassButton("AI 모델", onModel, dot = dot, fontSize = 11.sp)
        Spacer(Modifier.weight(1f))
        // ⛶ — 시스템 막대를 숨기고 가로로 크게 보기
        Surface(
            onClick = onFullscreen,
            shape = RoundedCornerShape(14.dp),
            color = GlassDark,
            modifier = Modifier.size(34.dp).border(1.dp, HairLine, RoundedCornerShape(14.dp)),
        ) {
            Box(contentAlignment = Alignment.Center) { FullscreenGlyph(InkWhite, Modifier.size(13.dp)) }
        }
    }
}

/* ── 초미니 서랍 ──────────────────────────────────────────────────── */

/**
 * 화면 아래에 붙은 **24dp 손잡이** 하나. 눌러도 열리고, 위로 끌어도 열린다.
 * 열린 서랍에는 4B 회로 해석 · 보기 · 재생 · 계통 · 요약이 모두 들어간다.
 */
@Composable
private fun BoxScope.BottomDrawer(
    state: AppState,
    onRead: () -> Unit,
    onSamples: () -> Unit,
    onModel: () -> Unit,
) {
    var drag by remember { mutableFloatStateOf(0f) }
    val density = LocalDensity.current
    val screenH = LocalConfiguration.current.screenHeightDp.dp
    val landscape = LocalConfiguration.current.orientation == android.content.res.Configuration.ORIENTATION_LANDSCAPE
    val panelH = if (landscape) {
        (screenH * 0.86f).coerceAtMost(340.dp)
    } else {
        (screenH * 0.56f).coerceAtMost(420.dp).coerceAtLeast(220.dp)
    }
    val handleH = 24.dp
    val collapsed = panelH - handleH
    val base by animateDpAsState(if (state.drawerOpen) 0.dp else collapsed, tween(220))
    val y = (base + with(density) { drag.toDp() }).coerceIn(0.dp, collapsed)
    val v = state.vision

    Surface(
        color = GlassDeep,
        shape = RoundedCornerShape(topStart = 18.dp, topEnd = 18.dp),
        modifier = Modifier
            .align(Alignment.BottomCenter)
            .fillMaxWidth()
            .height(panelH)
            .offset(y = y),
    ) {
        Column(Modifier.fillMaxSize()) {
            // 손잡이 줄 — 이 24dp 만 접혀 있을 때 보인다
            Box(
                Modifier
                    .fillMaxWidth()
                    .height(handleH)
                    .draggable(
                        state = rememberDraggableState { d -> drag += d },
                        orientation = Orientation.Vertical,
                        onDragStopped = { velocity ->
                            val moved = drag
                            drag = 0f
                            state.drawerOpen = when {
                                velocity < -300f -> true
                                velocity > 300f -> false
                                moved < -with(density) { 24.dp.toPx() } -> true
                                moved > with(density) { 24.dp.toPx() } -> false
                                else -> state.drawerOpen
                            }
                        },
                    )
                    .clickable { state.drawerOpen = !state.drawerOpen },
                contentAlignment = Alignment.Center,
            ) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Text(if (state.drawerOpen) "▾" else "▲", fontSize = 8.sp, color = InkSoft)
                    Spacer(Modifier.width(5.dp))
                    Text(
                        if (v?.hasSummary == true) "회로 해석" else if (state.vlmBusy) "4B가 읽는 중…" else "회로 해석",
                        fontSize = 11.sp,
                        color = InkWhite,
                    )
                    if (v?.hasSummary == true) {
                        Spacer(Modifier.width(6.dp))
                        Box(Modifier.size(5.dp).background(Color(0xFF3DDC84), CircleShape))
                    }
                }
            }

            DrawerContent(
                state = state,
                onRead = onRead,
                onSamples = onSamples,
                onModel = onModel,
            )
        }
    }
}

@Composable
private fun DrawerContent(
    state: AppState,
    onRead: () -> Unit,
    onSamples: () -> Unit,
    onModel: () -> Unit,
) {
    val v = state.vision
    val a = state.analysis
    Column(
        Modifier
            .fillMaxSize()
            .verticalScroll(rememberScrollState())
            .padding(start = 14.dp, end = 14.dp, bottom = 14.dp),
    ) {
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            Text("4B 회로 해석", fontSize = 13.sp, fontWeight = FontWeight.SemiBold, color = InkWhite)
            Spacer(Modifier.width(7.dp))
            Text(v?.model ?: "Qwen3.5-4B", fontSize = 9.sp, color = InkSoft)
            Spacer(Modifier.weight(1f))
            if (state.vlmAvailable && state.modelState?.complete == true && !state.vlmBusy) {
                GlassButton(if (v != null) "다시 읽기" else "4B로 읽기", onRead, fontSize = 11.sp)
            }
        }
        Spacer(Modifier.height(5.dp))
        when {
            v?.hasSummary == true -> Text(
                v.summary,
                fontSize = 12.sp,
                lineHeight = 18.sp,
                color = Color(0xFFE7EDF6),
            )
            state.vlmBusy -> Text("4B 가 도면을 읽고 있습니다 — 처음엔 1~2분 걸립니다.", fontSize = 11.sp, color = InkSoft)
            else -> Text(
                if (state.vlmAvailable) "사진을 넣고 [4B로 읽기] 를 누르면 이 자리에 이 계통도가 무엇인지, 흐름이 어떻게 되는지가 나옵니다."
                else "이 빌드에는 4B 온디바이스 런타임이 없습니다. AI 모델 창에서 판독 JSON 을 붙여넣어도 같은 자리에 앉습니다.",
                fontSize = 11.sp,
                lineHeight = 16.sp,
                color = InkSoft,
            )
        }

        Spacer(Modifier.height(10.dp))
        Divider(color = Color(0x22FFFFFF))
        Spacer(Modifier.height(8.dp))

        // ── 보기 · 재생 ────────────────────────────────────────────
        Row(
            Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()),
            horizontalArrangement = Arrangement.spacedBy(6.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            listOf("원본", "누끼", "AI 흐름").forEachIndexed { i, label ->
                GlassChip(label, state.view == i, onClick = { state.view = i })
            }
            Spacer(Modifier.width(2.dp))
            GlassButton(
                if (state.playing) "일시정지" else "재생",
                onClick = { state.playing = !state.playing },
                on = state.playing,
                fontSize = 11.sp,
            )
            listOf(1f, 2f).forEach { sp ->
                GlassChip(if (sp == 1f) "1x" else "2x", state.speed == sp) {
                    state.speed = sp
                    state.playing = true
                }
            }
        }

        // ── 계통(매체) — 색이 곧 매체 ───────────────────────────────
        if (a != null && a.loops.isNotEmpty()) {
            Spacer(Modifier.height(7.dp))
            Row(
                Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()),
                horizontalArrangement = Arrangement.spacedBy(6.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                a.loops.take(12).forEach { l ->
                    val on = state.loopFocus == l.id
                    GlassChip("${l.mediumKo} · ${l.edges}", on, dot = Color(parseColor(l.color))) {
                        state.loopFocus = if (on) null else l.id
                    }
                }
            }
        }

        // ── 한 줄 요약 ─────────────────────────────────────────────
        if (a != null) {
            Spacer(Modifier.height(8.dp))
            Text(
                "${a.domainKo} · 노드 ${a.nodes.size} · 연결 ${a.edges.size} · " +
                    "선 일치 ${oneDecimal(a.lineMatchPct)}% (${a.tracePasses}차 검증) · ${a.msTotal}ms",
                fontSize = 10.sp,
                lineHeight = 14.sp,
                color = InkSoft,
            )
            if (v != null) {
                Text(v.headline(), fontSize = 10.sp, lineHeight = 14.sp, color = InkSoft)
            }
        }

        Spacer(Modifier.height(10.dp))
        Row(horizontalArrangement = Arrangement.spacedBy(14.dp), verticalAlignment = Alignment.CenterVertically) {
            Text("샘플 계통도", Modifier.clickable { onSamples() }, fontSize = 11.sp, color = Color(0xFF8FB6FF))
            Text("AI 모델 · 내려받기", Modifier.clickable { onModel() }, fontSize = 11.sp, color = Color(0xFF8FB6FF))
            Spacer(Modifier.weight(1f))
            Text(
                "두 손가락 확대 · 두 번 탭 1:1 · 빈 곳을 누르면 멈춤",
                fontSize = 9.sp,
                color = Color(0xFF7D8CA3),
                maxLines = 2,
            )
        }
    }
}

/** 서랍 속 작은 칩 — 선택되면 흰 바탕에 검은 글자. */
@Composable
private fun GlassChip(
    label: String,
    selected: Boolean,
    dot: Color? = null,
    onClick: () -> Unit,
) {
    Surface(
        onClick = onClick,
        shape = RoundedCornerShape(12.dp),
        color = if (selected) Color(0xF2FFFFFF) else Color(0x1FFFFFFF),
    ) {
        Row(
            Modifier.padding(horizontal = 9.dp, vertical = 5.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            if (dot != null) {
                Box(Modifier.size(7.dp).background(dot, CircleShape))
                Spacer(Modifier.width(5.dp))
            }
            Text(
                label,
                fontSize = 11.sp,
                maxLines = 1,
                color = if (selected) Color(0xFF101828) else InkWhite,
            )
        }
    }
}

/* ── 도면 캔버스 ──────────────────────────────────────────────────── */

@Composable
private fun DiagramCanvas(
    state: AppState,
    modifier: Modifier = Modifier,
    onSelect: (DiagNode?, DiagEdge?) -> Unit,
) {
    val bmp: Bitmap? = when (state.view) {
        1 -> state.cutout
        else -> state.source
    }
    val image: ImageBitmap? = bmp?.asImageBitmap()
    if (image == null) {
        Box(modifier.background(Color(0xFFEFF2F7)), contentAlignment = Alignment.Center) {
            Column(horizontalAlignment = Alignment.CenterHorizontally) {
                Text("사진 한 장이면 흐름도가 흐릅니다", fontSize = 15.sp, color = Color(0xFF3B4658))
                Spacer(Modifier.height(4.dp))
                Text("위의 [사진] · [카메라] 로 시작하세요", fontSize = 11.sp, color = Color(0xFF7B8598))
            }
        }
        return
    }
    ZoomableDiagram(
        image = image,
        key = bmp,
        modifier = modifier,
        checker = state.view == 1,
        zoomBarBottom = 34.dp,
        onTapImage = { p, s ->
            val hit = hitTest(state, p.x, p.y, 22f / s.coerceAtLeast(0.01f))
            when {
                hit.line != null -> state.toggleLine(hit.line)
                hit.node != null || hit.edge != null -> onSelect(hit.node, hit.edge)
                else -> state.playing = !state.playing
            }
        },
        overlay = { c ->
            val a = state.analysis
            if (state.view == 2 && a != null) {
                val sel = state.selectedNode
                    ?: state.loopFocus?.let { id -> a.nodes.firstOrNull { it.loop == id } }
                OverlayPainter.draw(
                    c,
                    a,
                    showNodes = true,
                    showEdges = true,
                    selected = sel,
                    animate = state.playing,
                    phase = state.phase,
                    dimOthers = state.loopFocus != null || sel != null,
                    traceLayer = state.traceLayer,
                    selectedLine = state.selectedLine,
                    lineReversed = state.selectedLine?.let { state.reversedLines.contains(it.id) } ?: false,
                    vision = state.vision,
                )
            }
        },
    )
}

/** 도면 좌표에서 노드·연결·따라간 선을 찾는다. tol 은 화면 픽셀을 도면 좌표로 되돌린 값. */
private data class DiagHit(val node: DiagNode?, val edge: DiagEdge?, val line: DiagLine?)

private fun hitTest(state: AppState, ix: Float, iy: Float, tol: Float = 22f): DiagHit {
    val a = state.analysis ?: return DiagHit(null, null, null)
    val node = a.nodes.lastOrNull { ix >= it.x && ix <= it.x + it.w && iy >= it.y && iy <= it.y + it.h }
    if (node != null) return DiagHit(node, null, null)
    var best: DiagEdge? = null
    var bestD = tol
    for (e in a.edges) {
        for (i in 1 until e.pts.size) {
            val d = distToSeg(ix, iy, e.pts[i - 1].first, e.pts[i - 1].second, e.pts[i].first, e.pts[i].second)
            if (d < bestD) {
                bestD = d
                best = e
            }
        }
    }
    // 따라간 선은 손가락에 더 가깝게 맞춘다 (선이 촘촘해서)
    var bestLine: DiagLine? = null
    var bestLD = (tol * 0.6f).coerceAtLeast(5f)
    for (l in a.lines) {
        for (i in 1 until l.pts.size) {
            val d = distToSeg(ix, iy, l.pts[i - 1].first, l.pts[i - 1].second, l.pts[i].first, l.pts[i].second)
            if (d < bestLD) {
                bestLD = d
                bestLine = l
            }
        }
    }
    if (best == null && bestLine != null) return DiagHit(null, null, bestLine)
    return DiagHit(null, best, null)
}

/**
 * 도면 한 장을 담는 확대·이동 캔버스.
 *
 * - 안쪽에서 [clipToBounds] 로 잘라 UI 를 절대 덮지 않는다.
 * - 두 손가락 확대는 손가락 중심(centroid)을 붙들고, 이동은 그림 둘레에서 멈춘다.
 * - 두 번 탭하면 1:1 ↔ 2.2x, 구석의 ＋/－/1:1 단추로도 언제든 되돌린다.
 */
@Composable
private fun ZoomableDiagram(
    image: ImageBitmap,
    modifier: Modifier = Modifier,
    key: Any? = null,
    maxZoom: Float = 6f,
    checker: Boolean = false,
    background: Color = Color(0xFFE8ECF3),
    zoomBarAlign: Alignment = Alignment.BottomEnd,
    zoomBarBottom: Dp = 8.dp,
    onTapImage: ((Offset, Float) -> Unit)? = null,
    overlay: ((android.graphics.Canvas) -> Unit)? = null,
    corner: @Composable BoxScope.() -> Unit = {},
) {
    val resetKey = key ?: image
    var zoom by remember(resetKey) { mutableFloatStateOf(1f) }
    var pan by remember(resetKey) { mutableStateOf(Offset.Zero) }
    var box by remember { mutableStateOf(IntSize.Zero) }
    // 제스처는 resetKey 가 바뀔 때만 다시 시작하므로, 콜백은 최신 것으로 읽는다
    val currentTap by rememberUpdatedState(onTapImage)
    val iw = image.width
    val ih = image.height

    // 화면이 돌아가거나 상자 크기가 바뀌면 이동값을 새 상자에 다시 맞춘다
    LaunchedEffect(box, zoom) {
        pan = ZoomMath.clampPan(box, iw, ih, zoom, pan)
    }

    fun zoomTo(target: Float, focus: Offset) {
        val (z, p) = ZoomMath.zoomAbout(box, iw, ih, zoom, pan, target, focus, maxZoom)
        zoom = z
        pan = p
    }

    Box(modifier.clipToBounds().background(background)) {
        Canvas(
            Modifier
                .fillMaxSize()
                .onSizeChanged { box = it }
                .pointerInput(resetKey) {
                    detectTapGestures(
                        onTap = { tap ->
                            val (dx, dy, s) = ZoomMath.transform(box, iw, ih, zoom, pan)
                            currentTap?.invoke(ZoomMath.toImage(tap, dx, dy, s), s)
                        },
                        onDoubleTap = { tap ->
                            if (zoom > 1.02f) {
                                zoom = ZoomMath.MIN_ZOOM
                                pan = Offset.Zero
                            } else {
                                zoomTo(2.2f, tap)
                            }
                        },
                    )
                }
                .pointerInput(resetKey, maxZoom) {
                    detectTransformGestures { centroid, panChange, zoomChange, _ ->
                        val target = (zoom * zoomChange).coerceIn(ZoomMath.MIN_ZOOM, maxZoom)
                        if (target <= ZoomMath.MIN_ZOOM + 0.02f) {
                            // 1배 이하 — 정확히 원래 크기·가운데로 스냅
                            zoom = ZoomMath.MIN_ZOOM
                            pan = Offset.Zero
                        } else {
                            val (z, p) = ZoomMath.zoomAbout(box, iw, ih, zoom, pan, target, centroid, maxZoom)
                            zoom = z
                            pan = ZoomMath.clampPan(box, iw, ih, z, p + panChange)
                        }
                    }
                },
        ) {
            val (dx, dy, s) = ZoomMath.transform(box, iw, ih, zoom, pan)
            if (checker) drawChecker()
            drawImage(
                image,
                srcOffset = IntOffset.Zero,
                srcSize = IntSize(iw, ih),
                dstOffset = IntOffset(dx.roundToInt(), dy.roundToInt()),
                dstSize = IntSize((iw * s).roundToInt(), (ih * s).roundToInt()),
            )
            if (overlay != null && s > 0f) {
                withTransform({
                    translate(dx, dy)
                    scale(s, s, pivot = Offset.Zero)
                }) {
                    drawIntoCanvas { c -> overlay(c.nativeCanvas) }
                }
            }
        }
        corner()
        ZoomPill(
            zoom = zoom,
            align = zoomBarAlign,
            bottom = zoomBarBottom,
            onMinus = { zoomTo(ZoomMath.step(zoom, 1f / 1.6f, maxZoom), Offset(box.width / 2f, box.height / 2f)) },
            onPlus = { zoomTo(ZoomMath.step(zoom, 1.6f, maxZoom), Offset(box.width / 2f, box.height / 2f)) },
            onReset = {
                zoom = ZoomMath.MIN_ZOOM
                pan = Offset.Zero
            },
        )
    }
}

/** 구석의 반투명 ＋/－/1:1 단추 — 한 번 누르면 확실하게 먹는다. */
@Composable
private fun BoxScope.ZoomPill(
    zoom: Float,
    align: Alignment,
    bottom: Dp,
    onMinus: () -> Unit,
    onPlus: () -> Unit,
    onReset: () -> Unit,
) {
    Row(
        Modifier
            .align(align)
            .padding(start = 8.dp, end = 8.dp, top = 8.dp, bottom = bottom)
            .clip(RoundedCornerShape(16.dp))
            .background(GlassDark)
            .padding(horizontal = 3.dp, vertical = 2.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        PillButton("－", onMinus)
        PillButton("1:1", onReset)
        PillButton("＋", onPlus)
    }
}

@Composable
private fun PillButton(label: String, onClick: () -> Unit) {
    Box(
        Modifier
            .clip(RoundedCornerShape(12.dp))
            .clickable(onClick = onClick)
            .padding(horizontal = 9.dp, vertical = 5.dp),
        contentAlignment = Alignment.Center,
    ) {
        Text(label, color = Color.White, fontSize = 12.sp)
    }
}

/** 네 구석 모양의 "크게 보기" 그림 — 글자판에 없는 기호에 기대지 않는다. */
@Composable
private fun FullscreenGlyph(color: Color, modifier: Modifier = Modifier.size(12.dp)) {
    Canvas(modifier) {
        val w = size.width
        val l = w * 0.28f
        val sw = w * 0.12f
        val o = sw / 2f
        fun corner(x: Float, y: Float, dx: Float, dy: Float) {
            drawLine(color, Offset(x, y), Offset(x + dx * l, y), strokeWidth = sw, cap = androidx.compose.ui.graphics.StrokeCap.Round)
            drawLine(color, Offset(x, y), Offset(x, y + dy * l), strokeWidth = sw, cap = androidx.compose.ui.graphics.StrokeCap.Round)
        }
        corner(o, o, 1f, 1f)
        corner(w - o, o, -1f, 1f)
        corner(o, w - o, 1f, -1f)
        corner(w - o, w - o, -1f, -1f)
    }
}

/** 재생/일시정지 그림 — 이모지 대신 직접 그려 어느 폰에서나 같은 모양으로 보인다. */
@Composable
private fun PlayGlyph(playing: Boolean, color: Color, modifier: Modifier = Modifier.size(9.dp)) {
    Canvas(modifier) {
        if (playing) {
            val bw = size.width * 0.3f
            drawRect(color, Offset(size.width * 0.1f, 0f), Size(bw, size.height))
            drawRect(color, Offset(size.width * 0.6f, 0f), Size(bw, size.height))
        } else {
            val p = androidx.compose.ui.graphics.Path().apply {
                moveTo(size.width * 0.1f, 0f)
                lineTo(size.width * 0.98f, size.height / 2f)
                lineTo(size.width * 0.1f, size.height)
                close()
            }
            drawPath(p, color)
        }
    }
}

/** ⛶ 가로 전체화면 — 도면 100%, 시스템 막대는 숨긴다. */
@Composable
private fun FullscreenViewer(state: AppState, onClose: () -> Unit) {
    val bmp = if (state.view == 1) state.cutout else state.source
    val image = bmp?.asImageBitmap()
    Box(Modifier.fillMaxSize().background(Color(0xFF0B1220))) {
        if (image == null) {
            Text("도면이 없습니다", Modifier.align(Alignment.Center), color = Color.White, fontSize = 14.sp)
        } else {
            ZoomableDiagram(
                image = image,
                key = bmp,
                modifier = Modifier.fillMaxSize(),
                maxZoom = 8f,
                checker = state.view == 1,
                background = Color(0xFF0B1220),
                zoomBarAlign = Alignment.TopStart,
                zoomBarBottom = 8.dp,
                onTapImage = { p, s ->
                    if (state.view == 2) {
                        val hit = hitTest(state, p.x, p.y, 22f / s.coerceAtLeast(0.01f))
                        if (hit.line != null) state.toggleLine(hit.line) else state.playing = !state.playing
                    }
                },
                overlay = { c ->
                    val a = state.analysis
                    if (state.view == 2 && a != null) {
                        val sel = state.loopFocus?.let { id -> a.nodes.firstOrNull { it.loop == id } }
                        OverlayPainter.draw(
                            c,
                            a,
                            selected = sel,
                            animate = state.playing,
                            phase = state.phase,
                            dimOthers = state.loopFocus != null,
                            traceLayer = state.traceLayer,
                            selectedLine = state.selectedLine,
                            lineReversed = state.selectedLine?.let { state.reversedLines.contains(it.id) } ?: false,
                            vision = state.vision,
                        )
                    }
                },
            )
        }
        // 닫기 — 뒤로가기와 같은 역할
        Surface(
            onClick = onClose,
            modifier = Modifier.align(Alignment.TopEnd).padding(12.dp),
            shape = RoundedCornerShape(18.dp),
            color = Color(0xB3101828),
        ) {
            Text("✕ 닫기", Modifier.padding(horizontal = 12.dp, vertical = 7.dp), color = Color.White, fontSize = 12.sp)
        }
        FullscreenFlowBar(
            state,
            Modifier.align(Alignment.BottomStart).padding(start = 12.dp, end = 12.dp, bottom = 12.dp).fillMaxWidth(),
        )
    }
}

/** 전체화면 아래 왼쪽의 반투명 조작 막대 — 재생·속도·계통 고르기. */
@Composable
private fun FullscreenFlowBar(state: AppState, modifier: Modifier = Modifier) {
    val a = state.analysis
    Column(modifier, verticalArrangement = Arrangement.spacedBy(6.dp)) {
        Row(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically) {
            Surface(
                onClick = { state.playing = !state.playing },
                shape = RoundedCornerShape(14.dp),
                color = Color(0x99101828),
            ) {
                Row(Modifier.padding(horizontal = 11.dp, vertical = 7.dp), verticalAlignment = Alignment.CenterVertically) {
                    PlayGlyph(state.playing, Color.White)
                    Spacer(Modifier.width(5.dp))
                    Text(if (state.playing) "일시정지" else "재생", fontSize = 11.sp, color = Color.White)
                }
            }
            listOf(0.5f, 1f, 2f).forEach { sp ->
                val label = if (sp == 1f) "1x" else if (sp == 0.5f) "0.5x" else "2x"
                GlassChip(label, state.speed == sp) {
                    state.speed = sp
                    state.playing = true
                }
            }
        }
        if (a != null && a.loops.isNotEmpty()) {
            Row(
                Modifier.fillMaxWidth(0.78f).horizontalScroll(rememberScrollState()),
                horizontalArrangement = Arrangement.spacedBy(6.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                a.loops.take(12).forEach { l ->
                    val on = state.loopFocus == l.id
                    GlassChip("${l.mediumKo} · ${l.edges}", on, dot = Color(parseColor(l.color))) {
                        state.loopFocus = if (on) null else l.id
                    }
                }
            }
        }
    }
}

private fun distToSeg(px: Float, py: Float, x1: Float, y1: Float, x2: Float, y2: Float): Float {
    val dx = x2 - x1
    val dy = y2 - y1
    val l2 = dx * dx + dy * dy
    if (l2 < 0.01f) return kotlin.math.hypot(px - x1, py - y1)
    val t = (((px - x1) * dx + (py - y1) * dy) / l2).coerceIn(0f, 1f)
    return kotlin.math.hypot(px - (x1 + t * dx), py - (y1 + t * dy))
}

private fun androidx.compose.ui.graphics.drawscope.DrawScope.drawChecker() {
    val cell = 16f
    var y = 0f
    var row = 0
    while (y < size.height) {
        var x = 0f
        var col = 0
        while (x < size.width) {
            val c = if ((row + col) % 2 == 0) Color(0xFFF2F4F8) else Color(0xFFE4E8EF)
            drawRect(c, topLeft = Offset(x, y), size = Size(cell, cell))
            x += cell
            col++
        }
        y += cell
        row++
    }
}

/** 소수 한 자리 (로케일과 무관하게 점을 쓴다 — 엔진 숫자와 같은 표기) */
private fun oneDecimal(v: Float): String = String.format(java.util.Locale.US, "%.1f", v)

/* ── 편집 시트 (부품을 누르면 열린다 · 뇌가 함께 배운다) ────────────── */

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun NodeSheet(state: AppState, node: DiagNode, onClose: () -> Unit, onStartConnect: () -> Unit) {
    var name by remember(node.id) { mutableStateOf(node.label) }
    val cats = listOf(
        "source" to "수전 인입", "transformer" to "변압기", "breaker" to "차단기", "busbar" to "모선",
        "panel" to "배전반", "motor" to "전동기", "meter" to "계량기", "load" to "부하",
        "tank" to "저장 탱크", "pump" to "펌프", "valve" to "밸브", "hx" to "열교환기",
        "instrument" to "계기", "pid_controller" to "제어기", "piping" to "배관",
        "cooling_tower" to "냉각탑", "chiller" to "냉동기", "boiler" to "보일러", "ahu" to "공조기",
        "header" to "헤더", "fan" to "팬", "coil" to "코일", "room" to "실내", "duct" to "덕트",
        "hopper" to "호퍼", "silo" to "사일로", "blower" to "송풍기", "pond" to "저수조", "damper" to "댐퍼",
        "input" to "입력", "sensor" to "센서", "processor" to "처리부", "decision" to "판단 분기",
        "output" to "출력", "display" to "표시부", "power" to "전원부",
    )
    Column(Modifier.padding(horizontal = 18.dp, vertical = 6.dp).verticalScroll(rememberScrollState())) {
        Text("노드 편집", style = MaterialTheme.typography.titleLarge)
        Text(
            "${node.catKo} · ${node.role} · ${node.stage + 1}단계 · 신뢰 ${(node.conf * 100).roundToInt()}% · ${node.kind}",
            fontSize = 11.sp,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        Spacer(Modifier.height(10.dp))
        OutlinedTextField(
            value = name,
            onValueChange = { name = it },
            label = { Text("부품 이름") },
            singleLine = true,
            modifier = Modifier.fillMaxWidth(),
            keyboardOptions = KeyboardOptions(imeAction = ImeAction.Done, keyboardType = KeyboardType.Text),
        )
        Spacer(Modifier.height(8.dp))
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Button(
                onClick = { state.renameNode(node, name); onClose() },
                shape = RoundedCornerShape(10.dp),
            ) { Text("이름 저장 · 학습") }
            OutlinedButton(onClick = onStartConnect, shape = RoundedCornerShape(10.dp)) { Text("연결하기") }
        }
        Spacer(Modifier.height(12.dp))
        Text("부품 종류 바꾸기 (뇌가 함께 배웁니다)", fontSize = 12.sp, style = MaterialTheme.typography.titleMedium)
        Spacer(Modifier.height(6.dp))
        FlowChips(cats) { en, _ ->
            state.changeCategory(node, en)
            onClose()
        }
        Spacer(Modifier.height(12.dp))
        Divider()
        TextButton(
            onClick = { state.deleteNode(node); onClose() },
            colors = androidx.compose.material3.ButtonDefaults.textButtonColors(contentColor = Color(0xFFB42318)),
        ) { Text("이 노드 삭제") }
        Spacer(Modifier.height(20.dp))
    }
}

@Composable
private fun FlowChips(items: List<Pair<String, String>>, onClick: (String, String) -> Unit) {
    Column {
        items.chunked(3).forEach { row ->
            Row(horizontalArrangement = Arrangement.spacedBy(6.dp), modifier = Modifier.padding(vertical = 2.dp)) {
                row.forEach { (en, ko) ->
                    Surface(
                        onClick = { onClick(en, ko) },
                        shape = RoundedCornerShape(8.dp),
                        color = MaterialTheme.colorScheme.surfaceVariant,
                    ) {
                        Text(ko, Modifier.padding(horizontal = 9.dp, vertical = 6.dp), fontSize = 11.sp)
                    }
                }
            }
        }
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun EdgeSheet(state: AppState, edge: DiagEdge, onClose: () -> Unit) {
    val a = state.analysis?.nodes?.firstOrNull { it.id == edge.a }
    val b = state.analysis?.nodes?.firstOrNull { it.id == edge.b }
    Column(Modifier.padding(horizontal = 18.dp, vertical = 6.dp)) {
        Text("연결 편집", style = MaterialTheme.typography.titleLarge)
        Spacer(Modifier.height(6.dp))
        Text(
            "${a?.label ?: edge.a}  →  ${b?.label ?: edge.b}" + if (edge.arrow) "  (화살표 확인)" else "  (방향 미확인)",
            fontSize = 14.sp,
        )
        Spacer(Modifier.height(12.dp))
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Button(onClick = { state.reverseEdge(edge); onClose() }, shape = RoundedCornerShape(10.dp)) {
                Text("방향 뒤집기 · 학습")
            }
            OutlinedButton(onClick = onClose, shape = RoundedCornerShape(10.dp)) { Text("닫기") }
        }
        Spacer(Modifier.height(20.dp))
    }
}

/* ── 창: 샘플 · 모델 ───────────────────────────────────────────────── */

/** 4개 기본 샘플 — 상단 메뉴를 어지럽히지 않고 한 창에서 고른다. */
@Composable
internal fun SampleDialog(onDismiss: () -> Unit, onPick: (Int) -> Unit) {
    androidx.compose.ui.window.Dialog(onDismissRequest = onDismiss) {
        Surface(shape = RoundedCornerShape(16.dp), color = MaterialTheme.colorScheme.surface) {
            SamplePanel(onDismiss, onPick)
        }
    }
}

/** 샘플 창의 내용 (시험에서 그대로 그려 본다). */
@Composable
internal fun SamplePanel(onDismiss: () -> Unit, onPick: (Int) -> Unit) {
    Column(Modifier.padding(16.dp).width(300.dp)) {
        Text("샘플 계통도", style = MaterialTheme.typography.titleMedium, fontSize = 15.sp)
        Text("엔진에 들어 있는 4종 — 누르면 바로 읽습니다", fontSize = 10.sp, color = MaterialTheme.colorScheme.onSurfaceVariant)
        Spacer(Modifier.height(8.dp))
        listOf(
            Triple("① 전기 수배전", "DS · PF · CB · CT · L1/L2/L3", 0),
            Triple("② 설비·배관 P&ID", "펌프 · 밸브 · 탱크 · 열교환기", 1),
            Triple("③ 제품·로직 블록도", "입력 · 처리 · 판단 · 출력", 2),
            Triple("④ 공조설비", "냉동기 · 공조기 · 팬 · 덕트", 3),
        ).forEach { (title, sub, idx) ->
            Surface(
                onClick = { onPick(idx) },
                shape = RoundedCornerShape(10.dp),
                color = MaterialTheme.colorScheme.surfaceVariant,
                modifier = Modifier.fillMaxWidth().padding(vertical = 2.dp),
            ) {
                Column(Modifier.padding(horizontal = 10.dp, vertical = 7.dp)) {
                    Text(title, fontSize = 13.sp)
                    Text(sub, fontSize = 10.sp, color = MaterialTheme.colorScheme.onSurfaceVariant)
                }
            }
        }
        Spacer(Modifier.height(6.dp))
        TextButton(onClick = onDismiss, modifier = Modifier.align(Alignment.End)) { Text("닫기", fontSize = 12.sp) }
    }
}

/** 모델 · 2단계 판독 창. 런타임이 없는 빌드에서는 그 사실을 먼저 말한다. */
@Composable
internal fun ModelDialog(state: AppState, onDismiss: () -> Unit) {
    androidx.compose.ui.window.Dialog(onDismissRequest = onDismiss) {
        Surface(shape = RoundedCornerShape(18.dp), color = MaterialTheme.colorScheme.surface) {
            ModelPanel(state, onDismiss)
        }
    }
}

/** 모델 창의 진행 막대 — 진행률·완료 색을 한 곳에서 그린다. */
@Composable
private fun ProgressBar(pct: Float, done: Boolean, heightDp: Int, active: Boolean = false) {
    val r = RoundedCornerShape(heightDp.dp / 2)
    val fill = when {
        done -> Color(0xFF2E9E6B)
        active -> MaterialTheme.colorScheme.primary
        else -> MaterialTheme.colorScheme.primary.copy(alpha = 0.75f)
    }
    androidx.compose.foundation.layout.Box(
        Modifier.fillMaxWidth().height(heightDp.dp).background(MaterialTheme.colorScheme.surfaceVariant, r),
    ) {
        val w = (pct / 100f).coerceIn(0f, 1f)
        if (w > 0f) {
            androidx.compose.foundation.layout.Box(Modifier.fillMaxWidth(w).height(heightDp.dp).background(fill, r))
        }
    }
}

/** 모델 창의 내용 (시험에서 그대로 그려 본다). */
@Composable
internal fun ModelPanel(state: AppState, onDismiss: () -> Unit) {
    var paste by remember { mutableStateOf(state.visionText ?: "") }
    val ms = state.modelState
    val dl = state.download
    Column(
        Modifier
            .padding(16.dp)
            .width(330.dp)
            .verticalScroll(rememberScrollState()),
    ) {
        Text("Qwen3.5-4B 비전 판독", style = MaterialTheme.typography.titleMedium, fontSize = 15.sp)
        Spacer(Modifier.height(6.dp))

        // ── 런타임 상태를 정직하게 ──
        Surface(
            color = if (state.vlmAvailable) Color(0xFFE3F6EC) else Color(0xFFFFF4E5),
            shape = RoundedCornerShape(10.dp),
            modifier = Modifier.fillMaxWidth(),
        ) {
            Column(Modifier.padding(10.dp)) {
                Text(
                    if (state.vlmAvailable) "4B 온디바이스 런타임: 있음" else "4B 온디바이스 런타임: 이 빌드에는 미포함",
                    fontSize = 12.sp,
                    color = if (state.vlmAvailable) Color(0xFF146C43) else Color(0xFF8A4B00),
                )
                Text(
                    if (state.vlmAvailable) {
                        "내려받은 모델로 사진을 직접 읽습니다 (CPU · 0 토큰)."
                    } else {
                        "모델 파일은 지금도 내려받아 검증해 둘 수 있습니다. " +
                            "판독은 아래에 JSON 을 붙여넣거나, mistral.rs 런타임을 넣어 다시 빌드한 APK 에서 켜집니다 (vlm/README.md)."
                    },
                    fontSize = 10.sp,
                    color = if (state.vlmAvailable) Color(0xFF146C43) else Color(0xFF8A4B00),
                )
            }
        }

        Spacer(Modifier.height(8.dp))
        Text("모델 파일 (공개 · 로그인 불필요)", fontSize = 12.sp)
        Text("합계 약 3.4GB — Wi-Fi 에서 받는 것을 권합니다 (받는 동안 앱을 켜 두세요)", fontSize = 9.sp, color = MaterialTheme.colorScheme.onSurfaceVariant)
        val files = ms?.files ?: emptyList()
        if (files.isEmpty()) {
            Text("계획을 읽지 못했습니다", fontSize = 10.sp, color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
        // ── 전체(두 파일 합) 진행 ── v2.0.1: 받는 동안 실제 바이트로 움직인다
        if (files.isNotEmpty() && (dl != null || planHave(ms, dl) > 0)) {
            val allHave = planHave(ms, dl)
            val allPct = planPct(ms, dl)
            val allTotal = if ((ms?.total ?: 0L) > 0) ms!!.total else (dl?.planTotal ?: 0L)
            Column(Modifier.padding(vertical = 3.dp)) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Text("전체", fontSize = 11.sp, modifier = Modifier.weight(1f))
                    Text(
                        "${mbText(allHave)} / ${mbText(allTotal)} · ${allPct.toInt()}%",
                        fontSize = 10.sp,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
                Spacer(Modifier.height(3.dp))
                ProgressBar(allPct, allHave >= allTotal && allTotal > 0, 8)
            }
            Spacer(Modifier.height(2.dp))
        }
        files.forEach { f ->
            val shown = fileShownHave(f, dl)
            val pct = fileShownPct(f, dl)
            val active = dl?.running == true && dl.file == f.name
            Column(Modifier.padding(vertical = 3.dp)) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Text(f.name, fontSize = 11.sp, modifier = Modifier.weight(1f))
                    Text(
                        "${mbText(shown)} / ${mbText(f.expected)} · ${pct.toInt()}%",
                        fontSize = 10.sp,
                        color = if (active) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
                Spacer(Modifier.height(3.dp))
                ProgressBar(pct, f.status == "complete" || shown >= f.expected, 6, active)
                Text(
                    when {
                        active -> "받는 중…"
                        f.status == "complete" -> "다 받음" + if (f.arch.isNotEmpty()) " · GGUF ${f.arch}" else ""
                        f.status == "partial" -> "일부 받음 (이어받기 가능)"
                        f.status == "extra" -> "크기보다 큼 — 다시 받아야 합니다"
                        else -> "아직 없음"
                    },
                    fontSize = 9.sp,
                    color = if (active) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
        }
        // ── 상태 한 줄 — v2.0.1: 실패·완료·취소도 남는다(예전엔 running 일 때만 보였다)
        val line = downloadText(dl)
        if (line != null) {
            Spacer(Modifier.height(5.dp))
            val tone = downloadTone(dl)
            val tint = when (tone) {
                DmTone.RUNNING -> MaterialTheme.colorScheme.primary
                DmTone.OK -> Color(0xFF1B7F4B)
                DmTone.BAD -> Color(0xFFB3261E)
                DmTone.NEUTRAL -> MaterialTheme.colorScheme.onSurfaceVariant
            }
            val bg = when (tone) {
                DmTone.RUNNING -> MaterialTheme.colorScheme.primaryContainer.copy(alpha = 0.5f)
                DmTone.OK -> Color(0xFFE3F6EC)
                DmTone.BAD -> Color(0xFFFDE7E5)
                DmTone.NEUTRAL -> MaterialTheme.colorScheme.surfaceVariant
            }
            Surface(color = bg, shape = RoundedCornerShape(8.dp), modifier = Modifier.fillMaxWidth()) {
                Text(line, Modifier.padding(horizontal = 8.dp, vertical = 6.dp), fontSize = 10.sp, color = tint)
            }
        }
        Spacer(Modifier.height(6.dp))
        Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            if (dl?.running == true) {
                OutlinedButton(onClick = { state.cancelModelDownload() }, shape = RoundedCornerShape(9.dp)) {
                    Text("취소", fontSize = 11.sp)
                }
            } else {
                Button(onClick = { state.startModelDownload() }, shape = RoundedCornerShape(9.dp)) {
                    Text(downloadButtonLabel(dl, ms), fontSize = 11.sp)
                }
            }
            OutlinedButton(onClick = { state.deleteModel() }, shape = RoundedCornerShape(9.dp)) {
                Text("파일 지우기", fontSize = 11.sp)
            }
        }

        Spacer(Modifier.height(10.dp))
        Divider()
        Spacer(Modifier.height(8.dp))
        Text("2단계 판독 JSON", fontSize = 12.sp)
        Text(
            "모델이 읽은 부품·흐름 JSON 을 붙여넣으면 1단계가 따라간 선 위에 이름과 방향을 앉힙니다.",
            fontSize = 10.sp,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        OutlinedTextField(
            value = paste,
            onValueChange = { paste = it },
            modifier = Modifier.fillMaxWidth().height(110.dp),
            textStyle = androidx.compose.ui.text.TextStyle(fontSize = 10.sp),
            placeholder = { Text("{\"components\":[…],\"flows\":[…]}", fontSize = 10.sp) },
        )
        Spacer(Modifier.height(6.dp))
        Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            Button(
                onClick = {
                    state.applyVision(paste)
                    onDismiss()
                },
                shape = RoundedCornerShape(9.dp),
            ) { Text("판독 앉히기", fontSize = 11.sp) }
            if (state.vlmAvailable) {
                OutlinedButton(
                    onClick = {
                        state.runOnDeviceVision()
                        onDismiss()
                    },
                    shape = RoundedCornerShape(9.dp),
                ) { Text("지금 4B로 읽기", fontSize = 11.sp) }
            }
            if (state.visionText != null) {
                TextButton(onClick = { state.clearVision() }) { Text("끄기", fontSize = 11.sp) }
            }
        }
        Spacer(Modifier.height(4.dp))
        TextButton(onClick = onDismiss, modifier = Modifier.align(Alignment.End)) { Text("닫기", fontSize = 12.sp) }
    }
}
