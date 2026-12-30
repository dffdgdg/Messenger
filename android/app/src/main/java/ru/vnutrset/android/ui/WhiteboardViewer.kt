package ru.vnutrset.android.ui

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.nativeCanvas
import ru.vnutrset.android.data.BoardElementDto
import kotlin.math.atan2
import kotlin.math.cos
import kotlin.math.min
import kotlin.math.sin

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
 * Read-only Jetpack Compose canvas auto-fitting collaborative desktop whiteboard elements.
 */
@Composable
fun WhiteboardViewer(
    elements: List<BoardElementDto>,
    modifier: Modifier = Modifier,
) {
    if (elements.isEmpty()) {
        Box(
            modifier = modifier
                .fillMaxSize()
                .background(Color(0xFF111827)),
            contentAlignment = Alignment.Center,
        ) {
            Text(
                text = "Доска пуста — ожидание рисунков с ПК",
                style = MaterialTheme.typography.bodySmall,
                color = TextSecondary,
            )
        }
        return
    }

    val sorted = elements.sortedBy { it.zIndex }
    Canvas(
        modifier = modifier
            .fillMaxSize()
            .background(Color(0xFF111827)),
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
        if (!minX.isFinite() || !minY.isFinite()) return@Canvas
        val pad = 28f
        val worldW = (maxX - minX).coerceAtLeast(120f)
        val worldH = (maxY - minY).coerceAtLeast(120f)
        val scale = min((size.width - pad * 2f) / worldW, (size.height - pad * 2f) / worldH)
            .coerceIn(0.1f, 3f)
        val offX = (size.width - worldW * scale) * 0.5f - minX * scale
        val offY = (size.height - worldH * scale) * 0.5f - minY * scale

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
    }
}
