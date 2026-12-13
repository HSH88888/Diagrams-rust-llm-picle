package com.hsh.diagrambrain

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.net.Uri
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.compose.setContent
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.detectTransformGestures
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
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
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Surface
import androidx.compose.material3.Tab
import androidx.compose.material3.TabRow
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
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.drawscope.drawIntoCanvas
import androidx.compose.ui.graphics.drawscope.withTransform
import androidx.compose.ui.graphics.nativeCanvas
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.activity.ComponentActivity
import android.os.Bundle
import kotlin.math.roundToInt

/** 전체화면(가로 크게 보기)으로 띄운 도면. */
enum class FullscreenTarget { ANALYZE, REDRAW }

/** Compose 가 넘겨준 Context 가 테마 래퍼로 감싸져 있어도 액티비티를 찾는다. */
fun android.content.Context.findActivity(): android.app.Activity? {
    var c: android.content.Context? = this
    while (c is android.content.ContextWrapper) {
        if (c is android.app.Activity) return c
        c = c.baseContext
    }
    return c as? android.app.Activity
}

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
    var showSheet by remember { mutableStateOf(false) }
    var addDialog by remember { mutableStateOf(false) }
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
        if (bmp != null) state.loadBitmap(bmp) else state.status = "사진을 읽지 못했습니다"
    }
    val cameraFile = remember { mutableStateOf<java.io.File?>(null) }
    val takePicture = rememberLauncherForActivityResult(ActivityResultContracts.TakePicture()) { ok ->
        if (!ok) return@rememberLauncherForActivityResult
        cameraFile.value?.let { f ->
            val bmp = runCatching { BitmapFactory.decodeFile(f.absolutePath) }.getOrNull()
            if (bmp != null) state.loadBitmap(bmp) else state.status = "사진을 읽지 못했습니다"
        }
    }

    // ⛶ 가로 전체화면 — 열면 폰을 가로로 돌리고 시스템 막대를 숨긴다.
    // 닫기·뒤로가기·앱 이탈 어느 쪽이든 원래 방향(SCREEN_ORIENTATION_UNSPECIFIED)으로 돌린다.
    LaunchedEffect(state.fullscreen) {
        if (state.fullscreen != null) FullscreenWindow.enter(activity) else FullscreenWindow.exit(activity)
    }
    DisposableEffect(Unit) {
        onDispose { FullscreenWindow.exit(activity) }
    }
    BackHandler(enabled = state.fullscreen != null) { state.fullscreen = null }

    val fullTarget = state.fullscreen
    if (fullTarget != null) {
        FullscreenViewer(state, fullTarget, onClose = { state.fullscreen = null })
        return
    }

    val landscape = androidx.compose.ui.platform.LocalConfiguration.current.orientation ==
        android.content.res.Configuration.ORIENTATION_LANDSCAPE
    var samplesOpen by remember { mutableStateOf(false) }
    var modelOpen by remember { mutableStateOf(false) }

    Scaffold(
        topBar = {
            // 가로 화면에서는 제목을 왼쪽 패널이 맡는다 — 도면에 세로 자리를 다 준다
            if (!landscape) {
                Surface(color = Color(0xFF101828)) {
                    Column(Modifier.fillMaxWidth().padding(start = 18.dp, end = 18.dp, top = 12.dp, bottom = 10.dp)) {
                        Text(
                            "Rust LLM Diagram Brain",
                            color = Color.White,
                            fontSize = 19.sp,
                            style = MaterialTheme.typography.titleLarge,
                        )
                        Spacer(Modifier.height(2.dp))
                        Text(
                            "사진 한 장이면 계통도가 흐릅니다 — 순수 Rust Transformer 뇌 · 2단계 비전 판독",
                            color = Color(0xFFB7C3D8),
                            fontSize = 11.sp,
                        )
                    }
                }
            }
        },
        bottomBar = {
            if (!landscape) {
                StatusBar(state)
            }
        },
    ) { pad ->
        if (landscape) {
            LandscapeBody(
                state = state,
                modifier = Modifier.padding(pad),
                onPick = { pickImage.launch("image/*") },
                onCamera = {
                    val f = PhotoFile.create(context)
                    cameraFile.value = f
                    takePicture.launch(PhotoFile.uri(context, f))
                },
                onSelect = { node, edge ->
                    state.selectedNode = node
                    state.selectedEdge = edge
                    showSheet = node != null || edge != null
                },
                onAdd = { addDialog = true },
                pendingConnect = pendingConnect,
                onConnectTarget = { target ->
                    val first = pendingConnect
                    if (first != null && target != null && first.id != target.id) {
                        state.connect(first, target)
                    }
                    pendingConnect = null
                },
                onSamples = { samplesOpen = true },
                onModel = { modelOpen = true },
            )
        } else {
            Column(Modifier.padding(pad).fillMaxSize()) {
                TabRow(selectedTabIndex = state.tab, containerColor = MaterialTheme.colorScheme.surface) {
                    Tab(selected = state.tab == 0, onClick = { state.tab = 0 }, text = { Text("분석 · 편집") })
                    Tab(selected = state.tab == 1, onClick = { state.tab = 1 }, text = { Text("자동 재작도") })
                }
                if (state.tab == 0) {
                    AnalyzeTab(
                        state,
                        onPick = { pickImage.launch("image/*") },
                        onCamera = {
                            val f = PhotoFile.create(context)
                            cameraFile.value = f
                            takePicture.launch(PhotoFile.uri(context, f))
                        },
                        onSelect = { node, edge ->
                            state.selectedNode = node
                            state.selectedEdge = edge
                            showSheet = node != null || edge != null
                        },
                        onAdd = { addDialog = true },
                        pendingConnect = pendingConnect,
                        onConnectTarget = { target ->
                            val first = pendingConnect
                            if (first != null && target != null && first.id != target.id) {
                                state.connect(first, target)
                            }
                            pendingConnect = null
                        },
                        onSamples = { samplesOpen = true },
                        onModel = { modelOpen = true },
                    )
                } else {
                    RedrawTab(state, onModel = { modelOpen = true })
                }
            }
        }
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

    if (showSheet) {
        ModalBottomSheet(onDismissRequest = { showSheet = false; state.selectedNode = null; state.selectedEdge = null }) {
            val node = state.selectedNode
            val edge = state.selectedEdge
            if (node != null) {
                NodeSheet(
                    state,
                    node,
                    onClose = { showSheet = false; state.selectedNode = null },
                    onStartConnect = { pendingConnect = node; showSheet = false; state.selectedNode = null },
                )
            } else if (edge != null) {
                EdgeSheet(state, edge, onClose = { showSheet = false; state.selectedEdge = null })
            }
        }
    }

    if (addDialog) {
        AddNodeDialog(
            onDismiss = { addDialog = false },
            onAdd = { name, x, y ->
                state.addNode(name, x, y)
                addDialog = false
            },
        )
    }
}

@Composable
private fun AnalyzeTab(
    state: AppState,
    onPick: () -> Unit,
    onCamera: () -> Unit,
    onSelect: (DiagNode?, DiagEdge?) -> Unit,
    onAdd: () -> Unit,
    pendingConnect: DiagNode?,
    onConnectTarget: (DiagNode?) -> Unit,
    onSamples: () -> Unit,
    onModel: () -> Unit,
) {
    // 도면 자리를 넓히려고 영역 줄은 접어 둔다 (늘 보이는 한 줄만 남긴다)
    var tools by remember { mutableStateOf(false) }
    Column(Modifier.fillMaxSize()) {
        AnalyzeToolbar(
            state = state,
            onPick = onPick,
            onCamera = onCamera,
            onSamples = onSamples,
            onModel = onModel,
            tools = tools,
            onTools = { tools = !tools },
        )
        if (tools) {
            Row(
                Modifier.fillMaxWidth().padding(horizontal = 10.dp, vertical = 2.dp),
                horizontalArrangement = Arrangement.spacedBy(6.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text("영역", fontSize = 10.sp, color = MaterialTheme.colorScheme.onSurfaceVariant)
                listOf("자동", "전기", "배관", "로직").forEachIndexed { i, label ->
                    val sel = if (i == 0) state.domainHint == null else state.domainHint == i - 1
                    SegChip(label, sel, {
                        state.domainHint = if (i == 0) null else i - 1
                        state.reanalyze()
                    }, fontSize = 10.sp)
                }
                Spacer(Modifier.weight(1f))
                TextButton(
                    onClick = onAdd,
                    contentPadding = PaddingValues(horizontal = 8.dp, vertical = 2.dp),
                ) { Text("+ 노드", fontSize = 11.sp) }
            }
        }
        VisionStrip(state)
        if (state.view == 2) {
            FlowControls(state, compact = !tools)
        }
        if (pendingConnect != null) {
            Surface(color = MaterialTheme.colorScheme.secondaryContainer, modifier = Modifier.fillMaxWidth().padding(horizontal = 12.dp)) {
                Text(
                    "'${pendingConnect.label}' 에서 이을 노드를 누르세요",
                    Modifier.padding(8.dp),
                    fontSize = 12.sp,
                    color = MaterialTheme.colorScheme.onSecondaryContainer,
                )
            }
        }
        Box(Modifier.fillMaxWidth().weight(1f).padding(horizontal = 10.dp, vertical = 4.dp)) {
            AnalyzeCanvas(state, onSelect, pendingConnect, onConnectTarget)
        }
        CircuitSummaryCard(state, maxHeight = 104.dp)
        state.analysis?.let { a -> SummaryStrip(a) }
    }
}

/** 툴바 한 줄 — 사진·카메라·보기·샘플·모델. 가로 화면에서는 왼쪽 패널에 들어간다. */
@Composable
private fun AnalyzeToolbar(
    state: AppState,
    onPick: () -> Unit,
    onCamera: () -> Unit,
    onSamples: () -> Unit,
    onModel: () -> Unit,
    tools: Boolean,
    onTools: () -> Unit,
    compact: Boolean = false,
) {
    Column(Modifier.fillMaxWidth()) {
        Row(
            Modifier.fillMaxWidth().padding(start = 10.dp, end = 6.dp, top = 6.dp, bottom = 2.dp),
            horizontalArrangement = Arrangement.spacedBy(6.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Button(
                onClick = onPick,
                shape = RoundedCornerShape(9.dp),
                contentPadding = PaddingValues(horizontal = 12.dp, vertical = 6.dp),
            ) { Text("사진", fontSize = 12.sp) }
            OutlinedButton(
                onClick = onCamera,
                shape = RoundedCornerShape(9.dp),
                contentPadding = PaddingValues(horizontal = 10.dp, vertical = 6.dp),
            ) { Text("카메라", fontSize = 12.sp) }
            Surface(
                onClick = onSamples,
                shape = RoundedCornerShape(9.dp),
                color = MaterialTheme.colorScheme.surfaceVariant,
            ) { Text("샘플", Modifier.padding(horizontal = 9.dp, vertical = 6.dp), fontSize = 11.sp) }
            Surface(
                onClick = onModel,
                shape = RoundedCornerShape(9.dp),
                color = if (state.modelState?.complete == true) MaterialTheme.colorScheme.secondaryContainer
                else MaterialTheme.colorScheme.surfaceVariant,
            ) {
                Text(
                    if (state.vlmAvailable) "AI 모델" else "AI 모델 4B",
                    Modifier.padding(horizontal = 9.dp, vertical = 6.dp),
                    fontSize = 11.sp,
                )
            }
            if (!compact) {
                Spacer(Modifier.weight(1f))
                Surface(
                    onClick = onTools,
                    shape = RoundedCornerShape(8.dp),
                    color = if (tools) MaterialTheme.colorScheme.primaryContainer else MaterialTheme.colorScheme.surfaceVariant,
                ) {
                    Text(
                        if (tools) "▴ 접기" else "▾ 메뉴",
                        Modifier.padding(horizontal = 7.dp, vertical = 6.dp),
                        fontSize = 10.sp,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
            }
        }
        Row(
            Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).padding(horizontal = 10.dp, vertical = 2.dp),
            horizontalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            listOf("원본", "누끼", "AI 흐름").forEachIndexed { i, label ->
                SegChip(label, state.view == i, { state.view = i })
            }
        }
    }
}

/** 도면 캔버스 한 덩어리 (세로·가로 화면이 같이 쓴다). */
@Composable
private fun AnalyzeCanvas(
    state: AppState,
    onSelect: (DiagNode?, DiagEdge?) -> Unit,
    pendingConnect: DiagNode?,
    onConnectTarget: (DiagNode?) -> Unit,
) {
    Box(Modifier.fillMaxSize()) {
        DiagramCanvas(
            state = state,
            onSelect = { node, edge ->
                if (pendingConnect != null) {
                    onConnectTarget(node)
                } else {
                    onSelect(node, edge)
                }
            },
        )
        if (state.busy) {
            Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                CircularProgressIndicator()
            }
        }
    }
}

/** 2단계 판독 상태 한 줄 — 켜져 있으면 무엇을 읽었는지, 없으면 어떻게 켜는지. */
@Composable
private fun VisionStrip(state: AppState) {
    val v = state.vision
    if (v == null && state.visionText == null) return
    Surface(
        color = if (v != null) Color(0xFFEAF6F8) else MaterialTheme.colorScheme.surfaceVariant,
        modifier = Modifier.fillMaxWidth().padding(horizontal = 10.dp, vertical = 2.dp),
        shape = RoundedCornerShape(8.dp),
    ) {
        Row(Modifier.fillMaxWidth().padding(start = 8.dp, end = 4.dp, top = 4.dp, bottom = 4.dp), verticalAlignment = Alignment.CenterVertically) {
            // v2.0.2 — 좁은 가로 화면에서도 제목이 다른 칸을 밀어내지 않게 폭을 나눠 가진다
            Text(
                v?.headline() ?: "2단계 판독 JSON 준비됨",
                fontSize = 10.sp,
                lineHeight = 13.sp,
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
                color = if (v != null) Color(0xFF0B5163) else MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.weight(1f),
            )
            if (v != null && v.relabeled > 0) {
                Spacer(Modifier.width(6.dp))
                Text("이름 교정 ${v.relabeled}", fontSize = 10.sp, maxLines = 1, color = Color(0xFF0B5163))
                Spacer(Modifier.width(2.dp))
            }
            TextButton(
                onClick = { state.clearVision() },
                contentPadding = PaddingValues(horizontal = 6.dp, vertical = 0.dp),
            ) { Text("끄기", fontSize = 10.sp) }
        }
    }
}

/**
 * v2.0.2 — **4B 회로 해석** 카드.
 *
 * 2단계 판독(Qwen3.5-4B)이 한국어 해석(`summary`)을 줬을 때만 도면 바로 아래에 뜬다:
 * "이 계통도가 무엇이고 흐름이 어떻게 되는지"를 두세 문장으로. 접을 수 있고,
 * 세로 화면에서는 도면 자리를 먹지 않도록 높이를 제한해 안에서 굴린다.
 */
@Composable
internal fun CircuitSummaryCard(state: AppState, maxHeight: Dp? = null) {
    val v = state.vision ?: return
    if (!v.hasSummary) return
    var open by remember(v.summary) { mutableStateOf(true) }
    Surface(
        color = Color(0xFFF1F8FA),
        shape = RoundedCornerShape(10.dp),
        modifier = Modifier
            .fillMaxWidth()
            .padding(horizontal = 10.dp, vertical = 3.dp)
            .border(1.dp, Color(0xFFBFE3EA), RoundedCornerShape(10.dp)),
    ) {
        Column(Modifier.fillMaxWidth().padding(horizontal = 10.dp, vertical = 7.dp)) {
            Row(
                Modifier.fillMaxWidth().clickable { open = !open },
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(
                    "4B 회로 해석",
                    fontSize = 12.sp,
                    fontWeight = FontWeight.SemiBold,
                    color = Color(0xFF0B5163),
                )
                Spacer(Modifier.width(7.dp))
                Text(v.model, fontSize = 9.sp, color = Color(0xFF5C7A82))
                Spacer(Modifier.weight(1f))
                Text(
                    if (open) "▴ 접기" else "▾ 펼치기",
                    fontSize = 10.sp,
                    color = Color(0xFF0B5163),
                )
            }
            if (open) {
                Spacer(Modifier.height(4.dp))
                val scroll = rememberScrollState()
                Text(
                    v.summary,
                    fontSize = 12.sp,
                    lineHeight = 18.sp,
                    color = Color(0xFF1B2430),
                    modifier = if (maxHeight != null) {
                        Modifier.heightIn(max = maxHeight).verticalScroll(scroll)
                    } else {
                        Modifier
                    },
                )
            }
        }
    }
}

/** 작은 한 줄짜리 선택 칩 — 접힌 화면에서도 보기 방식·영역을 고를 수 있다. */
@Composable
private fun SegChip(
    label: String,
    selected: Boolean,
    onClick: () -> Unit,
    fontSize: androidx.compose.ui.unit.TextUnit = 11.sp,
) {
    Surface(
        onClick = onClick,
        shape = RoundedCornerShape(8.dp),
        color = if (selected) MaterialTheme.colorScheme.primaryContainer else MaterialTheme.colorScheme.surfaceVariant,
    ) {
        Text(
            label,
            Modifier.padding(horizontal = 8.dp, vertical = 5.dp),
            fontSize = fontSize,
            color = if (selected) MaterialTheme.colorScheme.onPrimaryContainer else MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }
}

@Composable
private fun FlowControls(state: AppState, compact: Boolean = false) {
    val a = state.analysis ?: return
    Column(Modifier.fillMaxWidth().padding(horizontal = 12.dp, vertical = 2.dp)) {
        Row(
            Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            Surface(
                onClick = { state.playing = !state.playing },
                shape = RoundedCornerShape(9.dp),
                color = if (state.playing) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.primaryContainer,
            ) {
                Text(
                    if (state.playing) "일시정지" else "재생",
                    Modifier.padding(horizontal = if (compact) 9.dp else 12.dp, vertical = if (compact) 4.dp else 6.dp),
                    fontSize = if (compact) 11.sp else 12.sp,
                    maxLines = 1,
                    softWrap = false,
                    color = if (state.playing) MaterialTheme.colorScheme.onPrimary else MaterialTheme.colorScheme.onPrimaryContainer,
                )
            }
            Text("속도", fontSize = 10.sp, color = MaterialTheme.colorScheme.onSurfaceVariant)
            listOf(0.5f, 1f, 2f).forEach { sp ->
                val label = if (sp == 1f) "1x" else if (sp == 0.5f) "0.5x" else "2x"
                SegChip(label, state.speed == sp, {
                    state.speed = sp
                    state.playing = true
                }, fontSize = 10.sp)
            }
            // compact(가로 화면 좁은 패널)에서는 계통 수를 여기 쓰지 않는다 —
            // 줄이 넘쳐 글자가 세로로 쪼개지는 것보다 요약줄에 두는 편이 낫다
        }
        if (!compact) {
            Row(
                Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).padding(top = 3.dp),
                horizontalArrangement = Arrangement.spacedBy(6.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                a.loops.take(10).forEach { l ->
                    val on = state.loopFocus == l.id
                    Surface(
                        onClick = { state.loopFocus = if (on) null else l.id },
                        shape = RoundedCornerShape(8.dp),
                        color = if (on) MaterialTheme.colorScheme.primaryContainer else MaterialTheme.colorScheme.surfaceVariant,
                    ) {
                        Row(Modifier.padding(horizontal = 8.dp, vertical = 4.dp), verticalAlignment = Alignment.CenterVertically) {
                            Box(Modifier.size(9.dp).background(Color(parseColor(l.color)), CircleShape))
                            Spacer(Modifier.width(5.dp))
                            Text("${l.mediumKo} · ${l.edges}", fontSize = 10.sp)
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun SampleChip(title: String, sub: String, onClick: () -> Unit) {
    Surface(
        onClick = onClick,
        shape = RoundedCornerShape(10.dp),
        color = MaterialTheme.colorScheme.surface,
        border = androidx.compose.foundation.BorderStroke(1.dp, MaterialTheme.colorScheme.outline),
    ) {
        Column(Modifier.padding(horizontal = 10.dp, vertical = 6.dp)) {
            Text(title, fontSize = 12.sp, style = MaterialTheme.typography.titleMedium)
            Text(sub, fontSize = 9.sp, color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
    }
}

@Composable
private fun DiagramCanvas(state: AppState, onSelect: (DiagNode?, DiagEdge?) -> Unit) {
    val bmp: Bitmap? = when (state.view) {
        1 -> state.cutout
        else -> state.source
    }
    val image: ImageBitmap? = bmp?.asImageBitmap()
    if (image == null) {
        Box(
            Modifier.fillMaxSize().background(Color(0xFFEFF2F7), RoundedCornerShape(12.dp)),
            contentAlignment = Alignment.Center,
        ) {
            Text("사진 선택 · 카메라 · 샘플 4종 중 하나로 시작하세요", fontSize = 13.sp, color = Color(0xFF667085))
        }
        return
    }
    ZoomableDiagram(
        image = image,
        key = bmp,
        modifier = Modifier.fillMaxSize(),
        checker = state.view == 1,
        onTapImage = { p, s ->
            val hit = hitTest(state, p.x, p.y, 22f / s.coerceAtLeast(0.01f))
            if (hit.line != null) state.toggleLine(hit.line) else onSelect(hit.node, hit.edge)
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
        corner = {
            Surface(
                onClick = { state.fullscreen = FullscreenTarget.ANALYZE },
                shape = RoundedCornerShape(16.dp),
                color = Color(0xD9101828),
                modifier = Modifier.align(Alignment.TopEnd).padding(8.dp),
            ) {
                Row(Modifier.padding(horizontal = 10.dp, vertical = 6.dp), verticalAlignment = Alignment.CenterVertically) {
                    FullscreenGlyph(Color.White)
                    Spacer(Modifier.width(5.dp))
                    Text("크게 보기", color = Color.White, fontSize = 11.sp)
                }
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

    Box(modifier.clipToBounds().background(background, RoundedCornerShape(12.dp))) {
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
    onMinus: () -> Unit,
    onPlus: () -> Unit,
    onReset: () -> Unit,
) {
    Row(
        Modifier
            .align(align)
            .padding(8.dp)
            .clip(RoundedCornerShape(16.dp))
            .background(Color(0xD91B2433))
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

/** 화면 100%를 도면에 내주는 가로 전체화면 뷰어. */
@Composable
private fun FullscreenViewer(state: AppState, target: FullscreenTarget, onClose: () -> Unit) {
    val bmp = if (target == FullscreenTarget.ANALYZE) {
        if (state.view == 1) state.cutout else state.source
    } else {
        state.redrawBitmap
    }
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
                checker = target == FullscreenTarget.ANALYZE && state.view == 1,
                background = Color(0xFF0B1220),
                zoomBarAlign = Alignment.TopStart,
                onTapImage = { p, s ->
                    if (target == FullscreenTarget.ANALYZE && state.view == 2) {
                        val hit = hitTest(state, p.x, p.y, 22f / s.coerceAtLeast(0.01f))
                        hit.line?.let { state.toggleLine(it) }
                    }
                },
                overlay = { c ->
                    if (target == FullscreenTarget.ANALYZE) {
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
                    } else {
                        val a = state.analysis
                        if (a != null && state.playing && a.redrawFlow.isNotEmpty()) {
                            OverlayPainter.drawFlow(c, a.redrawFlow, state.phase, state.redrawScale, state.loopFocus ?: -1)
                        }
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
        // 조작 막대는 아래 왼쪽에만, 안내는 위 가운데로 — 가로 화면에서 서로 겹치지 않는다
        FullscreenFlowBar(
            state,
            Modifier.align(Alignment.BottomStart).padding(start = 12.dp, end = 12.dp, bottom = 12.dp).fillMaxWidth(),
        )
        // 안내는 아래 오른쪽 — 계통 칩 줄(폭 78%)과 자리가 겹치지 않는다
        Text(
            "두 손가락 확대 · 두 번 탭 1:1",
            modifier = Modifier
                .align(Alignment.BottomEnd)
                .padding(end = 12.dp, bottom = 16.dp)
                .clip(RoundedCornerShape(12.dp))
                .background(Color(0x88101828))
                .padding(horizontal = 8.dp, vertical = 4.dp),
            color = Color(0xCCFFFFFF),
            fontSize = 10.sp,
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
                GlassPill(label, on = state.speed == sp) {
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
                    GlassPill("● ${l.mediumKo} · ${l.edges}", on = on, dot = l.color) {
                        state.loopFocus = if (on) null else l.id
                    }
                }
            }
        }
    }
}

@Composable
private fun GlassPill(text: String, on: Boolean = false, dot: String? = null, onClick: () -> Unit) {
    Surface(
        onClick = onClick,
        shape = RoundedCornerShape(14.dp),
        color = if (on) Color(0xE6FFFFFF) else Color(0x99101828),
    ) {
        Row(Modifier.padding(horizontal = 10.dp, vertical = 6.dp), verticalAlignment = Alignment.CenterVertically) {
            if (dot != null) {
                Box(Modifier.size(8.dp).background(Color(parseColor(dot)), CircleShape))
                Spacer(Modifier.width(5.dp))
            }
            Text(text, fontSize = 11.sp, color = if (on) Color(0xFF101828) else Color.White)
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

@Composable
private fun SummaryStrip(a: Analysis) {
    Surface(color = MaterialTheme.colorScheme.surface, modifier = Modifier.fillMaxWidth()) {
        Column(Modifier.padding(horizontal = 14.dp, vertical = 8.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(a.domainKo, style = MaterialTheme.typography.titleMedium, fontSize = 14.sp)
                Spacer(Modifier.width(10.dp))
                Text(
                    "노드 ${a.nodes.size} · 연결 ${a.edges.size} · 신뢰 ${(a.avgConf * 100).roundToInt()}%",
                    fontSize = 12.sp,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
                Spacer(Modifier.weight(1f))
                Text("${a.msTotal}ms", fontSize = 11.sp, color = MaterialTheme.colorScheme.onSurfaceVariant)
            }
            // v1.1.2 — 원본 위에 선을 그대로 댔을 때의 일치율 (자가검증 차수와 함께)
            Row(verticalAlignment = Alignment.CenterVertically) {
                Surface(
                    shape = RoundedCornerShape(7.dp),
                    color = if (a.lineMatchPct >= 95f) Color(0xFFE3F6EC) else Color(0xFFFDECEC),
                ) {
                    Text(
                        "선 일치 ${oneDecimal(a.lineMatchPct)}% (${a.tracePasses}차 검증)",
                        Modifier.padding(horizontal = 7.dp, vertical = 3.dp),
                        fontSize = 12.sp,
                        color = if (a.lineMatchPct >= 95f) Color(0xFF146C43) else Color(0xFFB42318),
                    )
                }
                Spacer(Modifier.width(8.dp))
                Text(
                    "선 ${a.lines.size}개 · 재현 ${a.lineRecallPct.roundToInt()}% · 정밀 ${a.linePrecisionPct.roundToInt()}%",
                    fontSize = 11.sp,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
            Text(
                a.notes.joinToString(" · "),
                fontSize = 11.sp,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                maxLines = 2,
            )
        }
    }
}

@Composable
private fun RedrawTab(state: AppState, onModel: () -> Unit = {}) {
    val bmp = state.redrawBitmap
    var note by remember { mutableStateOf("") }
    var report by remember { mutableStateOf(false) }
    Column(Modifier.fillMaxSize()) {
        Box(Modifier.fillMaxWidth().weight(1f).padding(horizontal = 10.dp, vertical = 6.dp)) {
            if (bmp == null) {
                Box(
                    Modifier.fillMaxSize().background(Color(0xFFEFF2F7), RoundedCornerShape(12.dp)),
                    contentAlignment = Alignment.Center,
                ) {
                    Text("분석을 마치면 여기에 깨끗한 재작도가 나옵니다", color = Color(0xFF667085), fontSize = 13.sp)
                }
            } else {
                RedrawCanvas(state, Modifier.fillMaxSize())
            }
        }
        FlowControls(state, compact = true)
        Row(
            Modifier.fillMaxWidth().padding(horizontal = 12.dp, vertical = 4.dp),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Button(
                onClick = { note = state.savePng() },
                modifier = Modifier.weight(1f),
                shape = RoundedCornerShape(10.dp),
                contentPadding = PaddingValues(vertical = 6.dp),
            ) { Text("PNG 저장", fontSize = 12.sp) }
            OutlinedButton(
                onClick = { note = state.shareSvg() },
                modifier = Modifier.weight(1f),
                shape = RoundedCornerShape(10.dp),
                contentPadding = PaddingValues(vertical = 6.dp),
            ) { Text("SVG 내보내기", fontSize = 12.sp) }
            OutlinedButton(
                onClick = onModel,
                shape = RoundedCornerShape(10.dp),
                contentPadding = PaddingValues(horizontal = 10.dp, vertical = 6.dp),
            ) { Text("AI 모델", fontSize = 12.sp) }
        }
        if (note.isNotEmpty()) {
            Text(note, Modifier.padding(horizontal = 14.dp, vertical = 4.dp), fontSize = 11.sp, color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
        state.analysis?.let { a ->
            Surface(color = MaterialTheme.colorScheme.surface, modifier = Modifier.fillMaxWidth()) {
                Column(Modifier.padding(horizontal = 12.dp, vertical = 4.dp)) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Text("흐름 요약 리포트", style = MaterialTheme.typography.titleMedium, fontSize = 13.sp)
                        Spacer(Modifier.width(8.dp))
                        Text(
                            "${a.domainKo} · 신뢰 ${(a.avgConf * 100).roundToInt()}%",
                            fontSize = 11.sp,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                        Spacer(Modifier.weight(1f))
                        TextButton(
                            onClick = { report = !report },
                            contentPadding = PaddingValues(horizontal = 6.dp, vertical = 2.dp),
                        ) { Text(if (report) "▴ 접기" else "▾ 펼치기", fontSize = 11.sp) }
                    }
                    if (report) {
                        Column(Modifier.height(150.dp).verticalScroll(rememberScrollState())) {
                            Text(
                                "${a.domainKo} · 평균 신뢰 ${(a.avgConf * 100).roundToInt()}% · 전문가 신뢰 ${(a.expertConf * 100).roundToInt()}%",
                                fontSize = 11.sp,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                            Spacer(Modifier.height(6.dp))
                            a.summary.forEach { line ->
                                Text("• $line", fontSize = 11.sp, modifier = Modifier.padding(vertical = 1.dp))
                            }
                            a.notes.forEach { line ->
                                Text("· $line", fontSize = 11.sp, color = MaterialTheme.colorScheme.onSurfaceVariant)
                            }
                            if (state.learnCount > 0) {
                                Text("· 사람 교정 ${state.learnCount}건이 뇌에 반영됨", fontSize = 11.sp, color = MaterialTheme.colorScheme.secondary)
                            }
                        }
                    }
                }
            }
        }
    }
}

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
        FlowChips(cats) { en, ko ->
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

@Composable
private fun AddNodeDialog(onDismiss: () -> Unit, onAdd: (String, Int, Int) -> Unit) {
    var name by remember { mutableStateOf("새 부품") }
    var xs by remember { mutableStateOf("60") }
    var ys by remember { mutableStateOf("60") }
    androidx.compose.ui.window.Dialog(onDismissRequest = onDismiss) {
        Surface(shape = RoundedCornerShape(16.dp), color = MaterialTheme.colorScheme.surface) {
            Column(Modifier.padding(18.dp)) {
                Text("노드 추가", style = MaterialTheme.typography.titleLarge)
                Spacer(Modifier.height(8.dp))
                OutlinedTextField(name, { name = it }, label = { Text("이름") }, singleLine = true)
                Row {
                    OutlinedTextField(xs, { xs = it }, label = { Text("x") }, modifier = Modifier.width(96.dp), singleLine = true)
                    Spacer(Modifier.width(8.dp))
                    OutlinedTextField(ys, { ys = it }, label = { Text("y") }, modifier = Modifier.width(96.dp), singleLine = true)
                }
                Spacer(Modifier.height(10.dp))
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    Button(onClick = { onAdd(name, xs.toIntOrNull() ?: 60, ys.toIntOrNull() ?: 60) }) { Text("추가") }
                    TextButton(onClick = onDismiss) { Text("취소") }
                }
            }
        }
    }
}


/** 재작도 캔버스 한 덩어리 (세로·가로 화면이 같이 쓴다). */
@Composable
private fun RedrawCanvas(state: AppState, modifier: Modifier = Modifier) {
    val bmp = state.redrawBitmap ?: return
    ZoomableDiagram(
        image = bmp.asImageBitmap(),
        key = bmp,
        modifier = modifier,
        maxZoom = 8f,
        background = Color(0xFFF7F9FC),
        overlay = { c ->
            val a = state.analysis
            if (a != null && state.playing && a.redrawFlow.isNotEmpty()) {
                OverlayPainter.drawFlow(c, a.redrawFlow, state.phase, state.redrawScale, state.loopFocus ?: -1)
            }
        },
        corner = {
            Surface(
                onClick = { state.fullscreen = FullscreenTarget.REDRAW },
                shape = RoundedCornerShape(16.dp),
                color = Color(0xD9101828),
                modifier = Modifier.align(Alignment.TopEnd).padding(8.dp),
            ) {
                Row(Modifier.padding(horizontal = 10.dp, vertical = 6.dp), verticalAlignment = Alignment.CenterVertically) {
                    FullscreenGlyph(Color.White)
                    Spacer(Modifier.width(5.dp))
                    Text("크게 보기", color = Color.White, fontSize = 11.sp)
                }
            }
        },
    )
}

/** 앱 아래 상태 줄 — 가로 화면에서는 왼쪽 패널이 대신한다. */
@Composable
private fun StatusBar(state: AppState) {
    Surface(color = MaterialTheme.colorScheme.surfaceVariant) {
        Row(Modifier.fillMaxWidth().padding(horizontal = 14.dp, vertical = 7.dp), verticalAlignment = Alignment.CenterVertically) {
            if (state.busy) {
                CircularProgressIndicator(Modifier.size(16.dp), strokeWidth = 2.dp)
                Spacer(Modifier.width(10.dp))
            }
            Text(
                state.status,
                fontSize = 12.sp,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                maxLines = 2,
            )
        }
    }
}

/**
 * 가로 화면 — 왼쪽 1/3 에 제목·탭·조작·요약, 오른쪽 2/3 에 도면을 세로 끝까지.
 * 도면이 0 높이로 찌그러지지 않고, 손가락이 갈 곳이 넓다.
 */
@Composable
private fun LandscapeBody(
    state: AppState,
    modifier: Modifier,
    onPick: () -> Unit,
    onCamera: () -> Unit,
    onSelect: (DiagNode?, DiagEdge?) -> Unit,
    onAdd: () -> Unit,
    pendingConnect: DiagNode?,
    onConnectTarget: (DiagNode?) -> Unit,
    onSamples: () -> Unit,
    onModel: () -> Unit,
) {
    var note by remember { mutableStateOf("") }
    Row(modifier.fillMaxSize()) {
        Column(
            Modifier
                .fillMaxWidth(LayoutMath.LEFT_FRACTION)
                .fillMaxHeight()
                .verticalScroll(rememberScrollState())
                .padding(start = 10.dp, end = 4.dp, top = 8.dp, bottom = 8.dp),
        ) {
            Text("Diagram Brain", fontSize = 15.sp, style = MaterialTheme.typography.titleMedium, color = Color(0xFF101828))
            Text("사진 한 장이면 계통도가 흐릅니다", fontSize = 10.sp, color = MaterialTheme.colorScheme.onSurfaceVariant)
            Spacer(Modifier.height(4.dp))
            TabRow(selectedTabIndex = state.tab, containerColor = MaterialTheme.colorScheme.surface) {
                Tab(selected = state.tab == 0, onClick = { state.tab = 0 }, text = { Text("분석", fontSize = 12.sp) })
                Tab(selected = state.tab == 1, onClick = { state.tab = 1 }, text = { Text("재작도", fontSize = 12.sp) })
            }
            if (state.tab == 0) {
                AnalyzeToolbar(
                    state = state,
                    onPick = onPick,
                    onCamera = onCamera,
                    onSamples = onSamples,
                    onModel = onModel,
                    tools = true,
                    onTools = {},
                    compact = true,
                )
                Row(
                    Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).padding(top = 2.dp),
                    horizontalArrangement = Arrangement.spacedBy(5.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text("영역", fontSize = 10.sp, color = MaterialTheme.colorScheme.onSurfaceVariant)
                    listOf("자동", "전기", "배관", "로직").forEachIndexed { i, label ->
                        val sel = if (i == 0) state.domainHint == null else state.domainHint == i - 1
                        SegChip(label, sel, {
                            state.domainHint = if (i == 0) null else i - 1
                            state.reanalyze()
                        }, fontSize = 10.sp)
                    }
                    TextButton(onClick = onAdd, contentPadding = PaddingValues(horizontal = 6.dp, vertical = 0.dp)) {
                        Text("+ 노드", fontSize = 10.sp)
                    }
                }
                CircuitSummaryCard(state)
                VisionStrip(state)
                if (state.view == 2) FlowControls(state, compact = true)
                if (pendingConnect != null) {
                    Text(
                        "'${pendingConnect.label}' 에서 이을 노드를 누르세요",
                        fontSize = 10.sp,
                        color = MaterialTheme.colorScheme.secondary,
                    )
                }
                Spacer(Modifier.height(4.dp))
                state.analysis?.let { a -> SummaryStrip(a) }
            } else {
                Row(horizontalArrangement = Arrangement.spacedBy(6.dp), modifier = Modifier.padding(vertical = 4.dp)) {
                    Button(
                        onClick = { note = state.savePng() },
                        shape = RoundedCornerShape(10.dp),
                        contentPadding = PaddingValues(horizontal = 10.dp, vertical = 6.dp),
                    ) { Text("PNG 저장", fontSize = 11.sp) }
                    OutlinedButton(
                        onClick = { note = state.shareSvg() },
                        shape = RoundedCornerShape(10.dp),
                        contentPadding = PaddingValues(horizontal = 8.dp, vertical = 6.dp),
                    ) { Text("SVG", fontSize = 11.sp) }
                    OutlinedButton(
                        onClick = onModel,
                        shape = RoundedCornerShape(10.dp),
                        contentPadding = PaddingValues(horizontal = 8.dp, vertical = 6.dp),
                    ) { Text("AI 모델", fontSize = 11.sp) }
                }
                FlowControls(state, compact = true)
                Spacer(Modifier.height(4.dp))
                state.analysis?.let { a -> SummaryStrip(a) }
            }
            if (note.isNotEmpty()) {
                Text(note, fontSize = 10.sp, color = MaterialTheme.colorScheme.onSurfaceVariant, modifier = Modifier.padding(top = 3.dp))
            }
            Spacer(Modifier.height(6.dp))
            Surface(color = MaterialTheme.colorScheme.surfaceVariant, shape = RoundedCornerShape(8.dp)) {
                Row(Modifier.padding(8.dp), verticalAlignment = Alignment.CenterVertically) {
                    if (state.busy) {
                        CircularProgressIndicator(Modifier.size(14.dp), strokeWidth = 2.dp)
                        Spacer(Modifier.width(8.dp))
                    }
                    Text(state.status, fontSize = 10.sp, color = MaterialTheme.colorScheme.onSurfaceVariant, maxLines = 3)
                }
            }
        }
        Box(
            Modifier
                .weight(2f)
                .fillMaxHeight()
                .padding(start = 4.dp, end = 8.dp, top = 8.dp, bottom = 8.dp),
        ) {
            if (state.tab == 0) {
                AnalyzeCanvas(state, onSelect, pendingConnect, onConnectTarget)
            } else if (state.redrawBitmap != null) {
                RedrawCanvas(state, Modifier.fillMaxSize())
            } else {
                Box(
                    Modifier.fillMaxSize().background(Color(0xFFEFF2F7), RoundedCornerShape(12.dp)),
                    contentAlignment = Alignment.Center,
                ) {
                    Text("분석을 마치면 여기에 깨끗한 재작도가 나옵니다", color = Color(0xFF667085), fontSize = 13.sp)
                }
            }
        }
    }
}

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
