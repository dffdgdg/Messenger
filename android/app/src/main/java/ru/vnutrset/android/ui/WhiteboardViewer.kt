package ru.vnutrset.android.ui

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.Draw
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.nativeCanvas
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.unit.dp
import ru.vnutrset.android.data.BoardElementDto
import ru.vnutrset.android.data.BoardPointDto
import kotlin.math.atan2
import kotlin.math.cos
import kotlin.math.min
import kotlin.math.sin

private val BOARD_COLORS = listOf("#3B82F6", "#10B981", "#EF4444", "#F59E0B", "#FFFFFF")

private fun parseBoardColor(hex: String, alpha: Float): Color {
    val clean = hex.trim().removePrefix("#")
    val rgb = clean.toLongOrNull(16) ?: 0x3B82F6L
    return if (clean.length == 6) {
        Color(((rgb or 0xFF000000L).toInt())).copy(alpha = alpha.coerceIn(0f, 1f))
    } else {
        Color(0xFF3B82F6).copy(alpha = alpha.coerceIn(0f, 1f))
    }
}

/**
 * Interactive collaborative Jetpack Compose canvas compatible with desktop whiteboard ops.
 */
@Composable
fun WhiteboardViewer(
    elements: List<BoardElementDto>,
    onAddStroke: (String, List<BoardPointDto>) -> Unit = { _, _ -> },
    onClearBoard: () -> Unit = {},
    modifier: Modifier = Modifier,
) {
    var drawMode by remember { mutableStateOf(false) }
    var activeColor by remember { mutableStateOf(BOARD_COLORS.first()) }
    val livePoints = remember { mutableStateListOf<BoardPointDto>() }
    var lastScale by remember { mutableStateOf(1f) }
    var lastOffX by remember { mutableStateOf(0f) }
    var lastOffY by remember { mutableStateOf(0f) }

    Column(modifier = modifier.fillMaxSize()) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .background(Color(0xFF0B1120))
                .padding(horizontal = 8.dp, vertical = 4.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                modifier = Modifier
                    .clip(RoundedCornerShape(999.dp))
                    .background(if (drawMode) BrandBlue else Color(0xFF1F2937))
                    .clickable { drawMode = !drawMode }
                    .padding(horizontal = 10.dp, vertical = 5.dp),
            ) {
                Icon(Icons.Default.Draw, contentDescription = null, tint = Color.White, modifier = Modifier.size(16.dp))
                Spacer(Modifier.width(4.dp))
                Text(
                    text = if (drawMode) "Перо вкл" else "Рисовать",
                    style = MaterialTheme.typography.labelSmall,
                    color = Color.White,
                )
            }
            if (drawMode) {
                for (hex in BOARD_COLORS) {
                    Box(
                        modifier = Modifier
                            .size(20.dp)
                            .clip(CircleShape)
                            .background(parseBoardColor(hex, 1f))
                            .border(
                                width = if (activeColor == hex) 2.dp else 1.dp,
                                color = if (activeColor == hex) Color.White else Color.Gray,
                                shape = CircleShape,
                            )
                            .clickable { activeColor = hex },
                    )
                }
            }
            Spacer(Modifier.weight(1f))
            IconButton(onClick = onClearBoard, modifier = Modifier.size(30.dp)) {
                Icon(Icons.Default.Delete, contentDescription = "Очистить", tint = DangerRed, modifier = Modifier.size(18.dp))
            }
        }

        Box(
            modifier = Modifier
                .fillMaxWidth()
                .weight(1f)
                .background(Color(0xFF111827)),
        ) {
            val sorted = elements.sortedBy { it.zIndex }
            Canvas(
                modifier = Modifier
                    .fillMaxSize()
                    .pointerInput(drawMode, activeColor) {
                        if (!drawMode) return@pointerInput
                        detectDragGestures(
                            onDragStart = { start ->
                                livePoints.clear()
                                val wx = (start.x - lastOffX) / lastScale
                                val wy = (start.y - lastOffY) / lastScale
                                livePoints.add(BoardPointDto(wx, wy))
                            },
                            onDrag = { change, _ ->
                                change.consume()
                                val wx = (change.position.x - lastOffX) / lastScale
                                val wy = (change.position.y - lastOffY) / lastScale
                                if (livePoints.size < 250) {
                                    livePoints.add(BoardPointDto(wx, wy))
                                }
                            },
                            onDragEnd = {
                                if (livePoints.size >= 2) {
                                    onAddStroke(activeColor, livePoints.toList())
                                }
                                livePoints.clear()
                            },
                            onDragCancel = { livePoints.clear() },
                        )
                    },
            ) {
                var minX = Float.POSITIVE_INFINITY
                var minY = Float.POSITIVE_INFINITY
                var maxX = Float.NEGATIVE_INFINITY
                var maxY = Float.NEGATIVE_INFINITY

                fun expand(px: Float, py: Float) {
                    if (px < minX) minX = px
                    if (py < minY) minY = py
                    if (px > maxX) maxX = px
                    if (py > maxY) maxY = py
                }

                for (el in sorted) {
                    when (el.shape) {
                        "stroke" -> el.points.forEach { expand(it.x, it.y) }
                        "line", "arrow" -> {
                            el.start?.let { expand(it.x, it.y) }
                            el.end?.let { expand(it.x, it.y) }
                        }
                        "rect", "diamond", "ellipse" -> {
                            expand(el.x, el.y)
                            expand(el.x + el.width, el.y + el.height)
                        }
                        "text" -> {
                            expand(el.x, el.y)
                            expand(el.x + el.text.length * el.fontSize * 0.6f, el.y + el.fontSize * 1.4f)
                        }
                    }
                }
                val scale: Float
                val offX: Float
                val offY: Float
                if (!minX.isFinite() || !minY.isFinite()) {
                    scale = (size.width / 800f).coerceIn(0.4f, 2f)
                    offX = 0f
                    offY = 0f
                } else {
                    val pad = 28f
                    val worldW = (maxX - minX).coerceAtLeast(120f)
                    val worldH = (maxY - minY).coerceAtLeast(120f)
                    scale = min((size.width - pad * 2f) / worldW, (size.height - pad * 2f) / worldH)
                        .coerceIn(0.1f, 3f)
                    offX = (size.width - worldW * scale) * 0.5f - minX * scale
                    offY = (size.height - worldH * scale) * 0.5f - minY * scale
                }
                lastScale = scale
                lastOffX = offX
                lastOffY = offY

                fun map(wx: Float, wy: Float) = Offset(wx * scale + offX, wy * scale + offY)

                for (el in sorted) {
                    val strokeCol = parseBoardColor(el.color, el.opacity)
                    val fillCol = el.fillColor?.takeIf { it.isNotBlank() }?.let { parseBoardColor(it, el.opacity * 0.5f) }
                    val sw = (el.strokeWidth * scale).coerceAtLeast(1.5f)
                    val stroke = Stroke(width = sw, cap = StrokeCap.Round, join = StrokeJoin.Round)

                    when (el.shape) {
                        "stroke" -> {
                            if (el.points.size >= 2) {
                                val path = Path().apply {
                                    val first = map(el.points[0].x, el.points[0].y)
                                    moveTo(first.x, first.y)
                                    for (i in 1 until el.points.size) {
                                        val pt = map(el.points[i].x, el.points[i].y)
                                        lineTo(pt.x, pt.y)
                                    }
                                }
                                drawPath(path, color = strokeCol, style = stroke)
                            }
                        }
                        "line", "arrow" -> {
                            val s = el.start ?: continue
                            val e = el.end ?: continue
                            val ps = map(s.x, s.y)
                            val pe = map(e.x, e.y)
                            drawLine(strokeCol, ps, pe, strokeWidth = sw, cap = StrokeCap.Round)
                            if (el.shape == "arrow") {
                                val angle = atan2((pe.y - ps.y).toDouble(), (pe.x - ps.x).toDouble())
                                val head = (14f * scale).coerceIn(8f, 24f)
                                val a1 = Offset(
                                    pe.x - (head * cos(angle - 0.5)).toFloat(),
                                    pe.y - (head * sin(angle - 0.5)).toFloat(),
                                )
                                val a2 = Offset(
                                    pe.x - (head * cos(angle + 0.5)).toFloat(),
                                    pe.y - (head * sin(angle + 0.5)).toFloat(),
                                )
                                drawLine(strokeCol, pe, a1, strokeWidth = sw, cap = StrokeCap.Round)
                                drawLine(strokeCol, pe, a2, strokeWidth = sw, cap = StrokeCap.Round)
                            }
                        }
                        "rect" -> {
                            val tl = map(minOf(el.x, el.x + el.width), minOf(el.y, el.y + el.height))
                            val sz = Size(kotlin.math.abs(el.width) * scale, kotlin.math.abs(el.height) * scale)
                            if (fillCol != null) drawRect(fillCol, topLeft = tl, size = sz)
                            drawRect(strokeCol, topLeft = tl, size = sz, style = stroke)
                        }
                        "ellipse" -> {
                            val tl = map(minOf(el.x, el.x + el.width), minOf(el.y, el.y + el.height))
                            val sz = Size(kotlin.math.abs(el.width) * scale, kotlin.math.abs(el.height) * scale)
                            if (fillCol != null) drawOval(fillCol, topLeft = tl, size = sz)
                            drawOval(strokeCol, topLeft = tl, size = sz, style = stroke)
                        }
                        "diamond" -> {
                            val x0 = minOf(el.x, el.x + el.width)
                            val y0 = minOf(el.y, el.y + el.height)
                            val w = kotlin.math.abs(el.width)
                            val h = kotlin.math.abs(el.height)
                            val path = Path().apply {
                                val top = map(x0 + w * 0.5f, y0)
                                val right = map(x0 + w, y0 + h * 0.5f)
                                val bot = map(x0 + w * 0.5f, y0 + h)
                                val left = map(x0, y0 + h * 0.5f)
                                moveTo(top.x, top.y)
                                lineTo(right.x, right.y)
                                lineTo(bot.x, bot.y)
                                lineTo(left.x, left.y)
                                close()
                            }
                            if (fillCol != null) drawPath(path, color = fillCol)
                            drawPath(path, color = strokeCol, style = stroke)
                        }
                        "text" -> {
                            val pos = map(el.x, el.y + el.fontSize)
                            val paint = android.graphics.Paint().apply {
                                isAntiAlias = true
                                color = android.graphics.Color.argb(
                                    (el.opacity.coerceIn(0f, 1f) * 255).toInt(),
                                    (strokeCol.red * 255).toInt(),
                                    (strokeCol.green * 255).toInt(),
                                    (strokeCol.blue * 255).toInt(),
                                )
                                textSize = (el.fontSize * scale).coerceIn(10f, 56f)
                            }
                            drawContext.canvas.nativeCanvas.drawText(el.text, pos.x, pos.y, paint)
                        }
                    }
                }
                if (livePoints.size >= 2) {
                    val livePath = Path().apply {
                        val first = map(livePoints[0].x, livePoints[0].y)
                        moveTo(first.x, first.y)
                        for (i in 1 until livePoints.size) {
                            val pt = map(livePoints[i].x, livePoints[i].y)
                            lineTo(pt.x, pt.y)
                        }
                    }
                    drawPath(
                        livePath,
                        color = parseBoardColor(activeColor, 1f),
                        style = Stroke(width = (3.5f * scale).coerceAtLeast(2f), cap = StrokeCap.Round, join = StrokeJoin.Round),
                    )
                }
            }
            if (elements.isEmpty() && livePoints.isEmpty()) {
                Text(
                    text = if (drawMode) "Рисуйте пальцем на доске" else "Доска пуста — нажмите «Рисовать»",
                    style = MaterialTheme.typography.bodySmall,
                    color = TextSecondary,
                    modifier = Modifier.align(Alignment.Center),
                )
            }
        }
    }
}
