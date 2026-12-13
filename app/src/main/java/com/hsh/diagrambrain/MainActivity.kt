package com.hsh.diagrambrain

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.compose.setContent
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.detectTransformGestures
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Divider
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilterChip
import androidx.compose.material3.FilterChipDefaults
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
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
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
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.activity.ComponentActivity
import android.os.Bundle
import kotlin.math.min
import kotlin.math.roundToInt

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

    Scaffold(
        topBar = {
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
                        "사진 한 장이면 계통도가 흐릅니다 — 순수 Rust Transformer 뇌 · 배관을 따라 흐르는 애니메이션",
                        color = Color(0xFFB7C3D8),
                        fontSize = 11.sp,
                    )
                }
            }
        },
        bottomBar = {
            if (state.busy) {
                Surface(color = MaterialTheme.colorScheme.surfaceVariant) {
                    Row(Modifier.fillMaxWidth().padding(10.dp), verticalAlignment = Alignment.CenterVertically) {
                        CircularProgressIndicator(Modifier.size(16.dp), strokeWidth = 2.dp)
                        Spacer(Modifier.width(10.dp))
                        Text(state.status, fontSize = 12.sp, color = MaterialTheme.colorScheme.onSurfaceVariant)
                    }
                }
            } else {
                Surface(color = MaterialTheme.colorScheme.surfaceVariant) {
                    Text(
                        state.status,
                        modifier = Modifier.fillMaxWidth().padding(horizontal = 14.dp, vertical = 7.dp),
                        fontSize = 12.sp,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
            }
        },
    ) { pad ->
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
                )
            } else {
                RedrawTab(state)
            }
        }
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
) {
    Column(Modifier.fillMaxSize()) {
        Row(
            Modifier.fillMaxWidth().padding(horizontal = 12.dp, vertical = 8.dp),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Button(onClick = onPick, shape = RoundedCornerShape(10.dp)) { Text("사진 선택") }
            OutlinedButton(onClick = onCamera, shape = RoundedCornerShape(10.dp)) { Text("카메라") }
            Spacer(Modifier.weight(1f))
            TextButton(onClick = onAdd) { Text("+ 노드") }
        }
        Row(
            Modifier.fillMaxWidth().padding(horizontal = 12.dp),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            SampleChip("① 계통도", "전기 수배전") { state.loadSample(0) }
            SampleChip("② P&ID", "설비·배관") { state.loadSample(1) }
            SampleChip("③ 블록도", "제품·로직") { state.loadSample(2) }
            SampleChip("④ 공조", "냉수·냉각수") { state.loadSample(3) }
        }
        Row(
            Modifier.fillMaxWidth().padding(horizontal = 12.dp, vertical = 8.dp),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            listOf("원본", "누끼", "AI 흐름").forEachIndexed { i, label ->
                FilterChip(
                    selected = state.view == i,
                    onClick = { state.view = i },
                    label = { Text(label, fontSize = 12.sp) },
                    colors = FilterChipDefaults.filterChipColors(
                        selectedContainerColor = MaterialTheme.colorScheme.primaryContainer,
                    ),
                )
            }
            Spacer(Modifier.weight(1f))
            val a = state.analysis
            if (a != null) {
                Text("신뢰 ${(a.avgConf * 100).roundToInt()}%", fontSize = 11.sp, color = MaterialTheme.colorScheme.onSurfaceVariant)
            }
        }
        Row(
            Modifier.fillMaxWidth().padding(horizontal = 12.dp),
            horizontalArrangement = Arrangement.spacedBy(6.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text("영역", fontSize = 11.sp, color = MaterialTheme.colorScheme.onSurfaceVariant)
            val names = listOf("자동", "전기", "배관", "로직")
            names.forEachIndexed { i, label ->
                val sel = if (i == 0) state.domainHint == null else state.domainHint == i - 1
                FilterChip(
                    selected = sel,
                    onClick = {
                        state.domainHint = if (i == 0) null else i - 1
                        state.reanalyze()
                    },
                    label = { Text(label, fontSize = 11.sp) },
                )
            }
        }
        if (state.view == 2) {
            FlowControls(state)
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
        state.analysis?.let { a -> SummaryStrip(a) }
    }
}

@Composable
private fun FlowControls(state: AppState) {
    val a = state.analysis ?: return
    Column(Modifier.fillMaxWidth().padding(horizontal = 12.dp, vertical = 2.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            Surface(
                onClick = { state.playing = !state.playing },
                shape = RoundedCornerShape(9.dp),
                color = if (state.playing) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.primaryContainer,
            ) {
                Text(
                    if (state.playing) "일시정지" else "재생",
                    Modifier.padding(horizontal = 12.dp, vertical = 6.dp),
                    fontSize = 12.sp,
                    color = if (state.playing) MaterialTheme.colorScheme.onPrimary else MaterialTheme.colorScheme.onPrimaryContainer,
                )
            }
            Text("속도", fontSize = 11.sp, color = MaterialTheme.colorScheme.onSurfaceVariant)
            listOf(0.5f, 1f, 2f).forEach { sp ->
                FilterChip(
                    selected = state.speed == sp,
                    onClick = { state.speed = sp; state.playing = true },
                    label = { Text(if (sp == 1f) "1x" else if (sp == 0.5f) "0.5x" else "2x", fontSize = 10.sp) },
                )
            }
        }
        Row(
            Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).padding(top = 2.dp),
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
        2 -> state.source
        else -> state.source
    }
    var zoom by remember { mutableFloatStateOf(1f) }
    var pan by remember { mutableStateOf(Offset.Zero) }
    var boxSize by remember { mutableStateOf(IntSize.Zero) }
    val image: ImageBitmap? = bmp?.asImageBitmap()
    if (image == null) {
        Box(
            Modifier.fillMaxSize().background(Color(0xFFEFF2F7), RoundedCornerShape(12.dp)),
            contentAlignment = Alignment.Center,
        ) {
            Text("사진 선택 · 카메라 · 샘플 3종 중 하나로 시작하세요", fontSize = 13.sp, color = Color(0xFF667085))
        }
        return
    }
    Canvas(
        Modifier
            .fillMaxSize()
            .background(Color(0xFFE8ECF3), RoundedCornerShape(12.dp))
            .onSizeChanged { boxSize = it }
            .pointerInput(image, state.analysis, state.view) {
                detectTapGestures { tap ->
                    val (dx, dy, s) = transform(boxSize, image.width, image.height, zoom, pan)
                    val ix = (tap.x - dx) / s
                    val iy = (tap.y - dy) / s
                    val a = state.analysis
                    if (a == null) return@detectTapGestures
                    val node = a.nodes.lastOrNull { ix >= it.x && ix <= it.x + it.w && iy >= it.y && iy <= it.y + it.h }
                    if (node != null) {
                        onSelect(node, null)
                        return@detectTapGestures
                    }
                    var best: DiagEdge? = null
                    var bestD = 22f
                    for (e in a.edges) {
                        for (i in 1 until e.pts.size) {
                            val d = distToSeg(ix, iy, e.pts[i - 1].first, e.pts[i - 1].second, e.pts[i].first, e.pts[i].second)
                            if (d < bestD) {
                                bestD = d
                                best = e
                            }
                        }
                    }
                    onSelect(null, best)
                }
            }
            .pointerInput(Unit) {
                detectTransformGestures { _, p, z, _ ->
                    zoom = (zoom * z).coerceIn(1f, 6f)
                    pan = pan + p
                }
            },
    ) {
        val (dx, dy, s) = transform(boxSize, image.width, image.height, zoom, pan)
        if (state.view == 1) {
            drawChecker()
        }
        drawImage(
            image,
            srcOffset = IntOffset.Zero,
            srcSize = IntSize(image.width, image.height),
            dstOffset = IntOffset(dx.roundToInt(), dy.roundToInt()),
            dstSize = IntSize((image.width * s).roundToInt(), (image.height * s).roundToInt()),
        )
        val a = state.analysis
        if (state.view == 2 && a != null) {
            withTransform({
                translate(dx, dy)
                scale(s, s, pivot = Offset.Zero)
            }) {
                drawIntoCanvas { c ->
                    val sel = state.selectedNode
                        ?: state.loopFocus?.let { id -> a.nodes.firstOrNull { it.loop == id } }
                    OverlayPainter.draw(
                        c.nativeCanvas,
                        a,
                        showNodes = true,
                        showEdges = true,
                        selected = sel,
                        animate = state.playing,
                        phase = state.phase,
                        dimOthers = state.loopFocus != null || sel != null,
                    )
                }
            }
        }
    }
}

private fun transform(box: IntSize, iw: Int, ih: Int, zoom: Float, pan: Offset): Triple<Float, Float, Float> {
    if (box.width == 0 || box.height == 0) return Triple(0f, 0f, 1f)
    val base = min(box.width.toFloat() / iw, box.height.toFloat() / ih)
    val s = base * zoom
    val dx = (box.width - iw * s) * 0.5f + pan.x
    val dy = (box.height - ih * s) * 0.5f + pan.y
    return Triple(dx, dy, s)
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

@Composable
private fun SummaryStrip(a: Analysis) {
    Surface(color = MaterialTheme.colorScheme.surface, modifier = Modifier.fillMaxWidth()) {
        Column(Modifier.padding(horizontal = 14.dp, vertical = 8.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(a.domainKo, style = MaterialTheme.typography.titleMedium, fontSize = 14.sp)
                Spacer(Modifier.width(10.dp))
                Text("노드 ${a.nodes.size} · 연결 ${a.edges.size}", fontSize = 12.sp, color = MaterialTheme.colorScheme.onSurfaceVariant)
                Spacer(Modifier.weight(1f))
                Text("${a.msTotal}ms", fontSize = 11.sp, color = MaterialTheme.colorScheme.onSurfaceVariant)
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
private fun RedrawTab(state: AppState) {
    val bmp = state.redrawBitmap
    var zoom by remember { mutableFloatStateOf(1f) }
    var pan by remember { mutableStateOf(Offset.Zero) }
    var boxSize by remember { mutableStateOf(IntSize.Zero) }
    var note by remember { mutableStateOf("") }
    Column(Modifier.fillMaxSize()) {
        Column(Modifier.fillMaxWidth().weight(1f)) {
            if (bmp == null) {
                Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                    Text("분석을 마치면 여기에 깨끗한 재작도가 나옵니다", color = Color(0xFF667085), fontSize = 13.sp)
                }
            } else {
                val image = bmp.asImageBitmap()
                Canvas(
                    Modifier
                        .fillMaxWidth()
                        .padding(10.dp)
                        .aspectRatio(image.width.toFloat() / image.height.toFloat())
                        .background(Color.White, RoundedCornerShape(12.dp))
                        .onSizeChanged { boxSize = it }
                        .pointerInput(Unit) {
                            detectTransformGestures { _, p, z, _ ->
                                zoom = (zoom * z).coerceIn(1f, 4f)
                                pan = pan + p
                            }
                        },
                ) {
                    val (dx, dy, s) = transform(boxSize, image.width, image.height, zoom, pan)
                    drawImage(
                        image,
                        srcOffset = IntOffset.Zero,
                        srcSize = IntSize(image.width, image.height),
                        dstOffset = IntOffset(dx.roundToInt(), dy.roundToInt()),
                        dstSize = IntSize((image.width * s).roundToInt(), (image.height * s).roundToInt()),
                    )
                    val a = state.analysis
                    if (a != null && state.playing && a.redrawFlow.isNotEmpty()) {
                        withTransform({
                            translate(dx, dy)
                            scale(s, s, pivot = Offset.Zero)
                        }) {
                            drawIntoCanvas { c ->
                                OverlayPainter.drawFlow(
                                    c.nativeCanvas,
                                    a.redrawFlow,
                                    state.phase,
                                    state.redrawScale,
                                    state.loopFocus ?: -1,
                                )
                            }
                        }
                    }
                }
                Spacer(Modifier.weight(1f))
            }
        }
        FlowControls(state)
        Row(
            Modifier.fillMaxWidth().padding(horizontal = 12.dp),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Button(
                onClick = { note = state.savePng() },
                modifier = Modifier.weight(1f),
                shape = RoundedCornerShape(10.dp),
            ) { Text("PNG 저장") }
            OutlinedButton(
                onClick = { note = state.shareSvg() },
                modifier = Modifier.weight(1f),
                shape = RoundedCornerShape(10.dp),
            ) { Text("SVG 내보내기") }
        }
        if (note.isNotEmpty()) {
            Text(note, Modifier.padding(horizontal = 14.dp, vertical = 6.dp), fontSize = 11.sp, color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
        state.analysis?.let { a ->
            Card(
                Modifier.fillMaxWidth().padding(10.dp),
                colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surface),
                shape = RoundedCornerShape(14.dp),
            ) {
                Column(Modifier.padding(12.dp).height(150.dp).verticalScroll(rememberScrollState())) {
                    Text("흐름 요약 리포트", style = MaterialTheme.typography.titleMedium, fontSize = 14.sp)
                    Spacer(Modifier.height(4.dp))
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
