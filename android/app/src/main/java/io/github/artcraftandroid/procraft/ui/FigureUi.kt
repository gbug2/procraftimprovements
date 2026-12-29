package io.github.artcraftandroid.procraft.ui

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.awaitHorizontalTouchSlopOrCancellation
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.horizontalDrag
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.requiredSize
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.input.pointer.PointerId
import androidx.compose.ui.input.pointer.PointerInputChange
import androidx.compose.ui.input.pointer.PointerType
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import io.github.artcraftandroid.procraft.canvas.CanvasViewModel
import io.github.artcraftandroid.procraft.core.BodyBuild
import io.github.artcraftandroid.procraft.core.BodySurface
import io.github.artcraftandroid.procraft.core.FigureChoice
import io.github.artcraftandroid.procraft.core.FigureLight
import io.github.artcraftandroid.procraft.core.FigureLightKind
import io.github.artcraftandroid.procraft.core.FigureShown
import io.github.artcraftandroid.procraft.core.FigureSlider
import io.github.artcraftandroid.procraft.core.FigureWeaponGroup
import io.github.artcraftandroid.procraft.core.WeaponPlace
import io.github.artcraftandroid.procraft.core.figureWeaponGroups
import io.github.artcraftandroid.procraft.tr
import kotlin.math.atan2

private val FigureBarHeight = 64.dp
private val FigurePanelWidth = 300.dp

/** From this wide, the figures are picked in the bar itself and the panel stands open from the start. */
private val WideFrom = 900.dp

/** A tap with two or three fingers is over by this long after the first came down. */
private const val TAP_MILLIS = 300L

/** What the fingers on the Poser's view have done, told to the figure. */
internal interface FigureTouches {
    /** Takes hold of the part at [at]; false where there is none. */
    fun press(at: Offset): Boolean
    fun drag(to: Offset)
    fun turn(by: Offset)
    fun move(to: Offset, by: Offset, scale: Float, radians: Float)
    fun letGo()
    fun tapBeside()
    fun undo()
    fun redo()
}

/** What the Poser's panel does to the lights, and a drag of their handles. */
internal interface FigureLighting {
    fun choose(light: UInt?)
    fun add(kind: FigureLightKind)
    fun remove()
    fun switch(light: UInt, on: Boolean)
    fun color(color: UInt)
    fun move(to: Offset, aim: Boolean)
    fun preset(key: String)
    fun shadows(on: Boolean)
}

/** How near a light's handle a finger takes it. */
private val LightReach = 28.dp

/**
 * [on] while the lights are set: a drag from a light's handle, or from what the chosen one is aimed
 * at, moves that; any other touch is the figure's.
 */
private class LightTouches(val on: FigureTouches, val lighting: FigureLighting, val reach: Float, val now: () -> FigureShown) : FigureTouches by on {
    /** The handle held: whether it is the aim's. */
    private var held: Boolean? = null

    override fun press(at: Offset): Boolean {
        val figure = now()
        val near = figure.lights.withIndex().map { (i, l) -> i to (Offset(l.x, l.y) - at).getDistance() }.minByOrNull { it.second }
        val chosen = figure.light?.let { figure.lights.getOrNull(it.toInt()) }
        val (aimX, aimY) = chosen?.aimX to chosen?.aimY
        val aim = if (aimX != null && aimY != null) (Offset(aimX, aimY) - at).getDistance() else Float.MAX_VALUE
        held = when {
            aim < reach && aim < (near?.second ?: Float.MAX_VALUE) -> true
            near != null && near.second < reach -> false.also { lighting.choose(near.first.toUInt()) }
            else -> null
        }
        return held != null || on.press(at)
    }

    override fun drag(to: Offset) {
        val aim = held
        if (aim == null) on.drag(to) else lighting.move(to, aim)
    }

    override fun letGo() {
        held = null
        on.letGo()
    }
}

/** What the Poser's panel does to the body's build and the weapons. */
internal interface FigureOutfit {
    fun build(build: BodyBuild)
    fun surface(surface: BodySurface)
    fun buildReset()
    fun addWeapon(key: String, place: WeaponPlace)
    fun placeWeapon(place: WeaponPlace)
    fun flipWeapon()
    fun copyWeapon()
    fun removeWeapon()
}

/** How far two fingers are apart, and at what angle. */
private fun spread(a: PointerInputChange, b: PointerInputChange): Offset = b.position - a.position

/**
 * The Poser's touches: a drag from a part of the figure poses it, one from beside it turns the
 * whole; two fingers move, size and roll it; a tap chooses a part, or beside the figure none; a tap
 * with two fingers undoes and with three redoes, as on the canvas. While the pen is down a hand
 * resting on the screen does nothing.
 */
internal fun Modifier.figureTouches(to: FigureTouches): Modifier = pointerInput(to) {
    val slop = viewConfiguration.touchSlop
    awaitEachGesture {
        val down = awaitFirstDown()
        down.consume()
        val pen = down.type == PointerType.Stylus || down.type == PointerType.Eraser
        // null until a lone finger has gone past the slop: then whether it has a part
        var holds: Boolean? = null
        var last = down.position
        // the two fingers' middle and how they lie to each other, last seen, and which two they are
        var two: Pair<Offset, Offset>? = null
        var pair: Pair<PointerId, PointerId>? = null
        var most = 1
        var moved = false
        var end = down.uptimeMillis
        while (true) {
            val ev = awaitPointerEvent()
            ev.changes.forEach { it.consume() }
            end = ev.changes.maxOf { it.uptimeMillis }
            val pressed = ev.changes.filter { it.pressed && (!pen || it.type == down.type) }
            if (pressed.isEmpty()) break
            most = maxOf(most, pressed.size)
            if (pressed.size >= 2) {
                if (holds != null) {
                    // a second finger ends the first one's drag
                    to.letGo()
                    holds = null
                }
                val middle = (pressed[0].position + pressed[1].position) / 2f
                val apart = spread(pressed[0], pressed[1])
                // (another finger down or up: from there, not with a jump)
                val same = pair == pressed[0].id to pressed[1].id
                pair = pressed[0].id to pressed[1].id
                val was = two.takeIf { same }
                if (was != null) {
                    if (!moved && ((middle - was.first).getDistance() > slop || (apart - was.second).getDistance() > slop)) {
                        moved = true
                    } else if (moved) {
                        val scale = apart.getDistance() / was.second.getDistance().coerceAtLeast(1f)
                        var turn = atan2(apart.y, apart.x) - atan2(was.second.y, was.second.x)
                        if (turn > Math.PI) turn -= (2 * Math.PI).toFloat()
                        if (turn < -Math.PI) turn += (2 * Math.PI).toFloat()
                        to.move(middle, middle - was.first, scale, turn)
                    }
                }
                // (held where it began until it is past the slop)
                if (was == null || moved) two = middle to apart
            } else if (most == 1) {
                val c = pressed[0]
                if (holds == null && (c.position - down.position).getDistance() > slop) {
                    holds = to.press(down.position)
                    last = c.position
                    moved = true
                }
                when (holds) {
                    true -> to.drag(c.position)
                    false -> to.turn(c.position - last)
                    null -> Unit
                }
                last = c.position
            } else {
                // back to one finger: nothing more until all are up
                two = null
            }
        }
        when {
            moved -> to.letGo()
            most == 1 -> {
                if (!to.press(down.position)) to.tapBeside()
                to.letGo()
            }
            end - down.uptimeMillis > TAP_MILLIS -> Unit
            most == 2 -> to.undo()
            most == 3 -> to.redo()
        }
    }
}

/**
 * The Poser over the canvas: a body, a hand or a head (or a 3D model from a file) where it will lie
 * in the drawing, a dot on each joint; its bar (which figure, undo and redo, the panel, Cancel and
 * Done) and its panel: poses to begin from, the chosen part's sliders, and how the figure is seen.
 */
@Composable
fun Poser(vm: CanvasViewModel) {
    if (vm.figureComing && vm.figure == null) {
        // (a moment, the first time a figure is made)
        Box(
            Modifier.fillMaxSize().pointerInput(Unit) { awaitPointerEventScope { while (true) awaitPointerEvent().changes.forEach { it.consume() } } },
            contentAlignment = Alignment.Center,
        ) { CircularProgressIndicator(color = Pc.Accent) }
        return
    }
    val figure = vm.figure ?: return
    BackHandler { vm.closeFigure(keep = false) }
    var touched by remember { mutableStateOf(false) }
    val touches = remember(vm) {
        object : FigureTouches {
            override fun press(at: Offset) = vm.figurePress(at.x, at.y).also { touched = true }
            override fun drag(to: Offset) { vm.figureDrag(to.x, to.y) }
            override fun turn(by: Offset) { vm.figureTurn(by.x, by.y) }
            override fun move(to: Offset, by: Offset, scale: Float, radians: Float) {
                touched = true
                vm.figureMove(to.x, to.y, by.x, by.y, scale, radians)
            }
            override fun letGo() { vm.figureLetGo() }
            override fun tapBeside() { vm.figureChooseNone() }
            override fun undo() = vm.undo()
            override fun redo() = vm.redo()
        }
    }
    val outfit = remember(vm) {
        object : FigureOutfit {
            override fun build(build: BodyBuild) { vm.figureBuild(build) }
            override fun surface(surface: BodySurface) { vm.figureSurface(surface) }
            override fun buildReset() { vm.figureBuildReset() }
            override fun addWeapon(key: String, place: WeaponPlace) { vm.figureWeaponAdd(key, place) }
            override fun placeWeapon(place: WeaponPlace) { vm.figureWeaponPlace(place) }
            override fun flipWeapon() { vm.figureWeaponFlip() }
            override fun copyWeapon() { vm.figureWeaponCopy() }
            override fun removeWeapon() { vm.figureWeaponRemove() }
        }
    }
    val lighting = remember(vm) {
        object : FigureLighting {
            override fun choose(light: UInt?) { vm.figureLightChoose(light) }
            override fun add(kind: FigureLightKind) { vm.figureLightAdd(kind) }
            override fun remove() { vm.figureLightRemove() }
            override fun switch(light: UInt, on: Boolean) { vm.figureLightSwitch(light, on) }
            override fun color(color: UInt) { vm.figureLightColor(color) }
            override fun move(to: Offset, aim: Boolean) { vm.figureLightMove(to.x, to.y, aim) }
            override fun preset(key: String) { vm.figureLightPreset(key) }
            override fun shadows(on: Boolean) { vm.figureShadows(on) }
        }
    }
    val weapons = remember { figureWeaponGroups() }
    PoserScreen(
        figure, touches, outfit, lighting, weapons, hint = !touched, busy = vm.figureComing,
        onFigure = vm::chooseFigure, onPreset = { vm.figurePreset(it) }, onSlide = { id, v -> vm.figureSlide(id, v) }, onLetGo = { vm.figureLetGo() },
        onMirror = { vm.figureMirror() }, onReset = { vm.figureReset() }, onUndo = vm::undo, onRedo = vm::redo, onClose = vm::closeFigure,
    )
}

/** The figures to choose from, by name. */
internal fun figureNames(): List<Pair<FigureChoice, String>> = listOf(
    FigureChoice.BODY to tr("Body"),
    FigureChoice.LEFT_HAND to tr("Left hand"),
    FigureChoice.RIGHT_HAND to tr("Right hand"),
    FigureChoice.HEAD to tr("Head"),
    FigureChoice.WEAPONS to tr("Weapons"),
)

@Composable
internal fun PoserScreen(
    figure: FigureShown,
    touches: FigureTouches,
    outfit: FigureOutfit,
    lighting: FigureLighting,
    weapons: List<FigureWeaponGroup>,
    hint: Boolean,
    busy: Boolean,
    onFigure: (FigureChoice) -> Unit,
    onPreset: (String) -> Unit,
    onSlide: (UInt, Float) -> Unit,
    onLetGo: () -> Unit,
    onMirror: () -> Unit,
    onReset: () -> Unit,
    onUndo: () -> Unit,
    onRedo: () -> Unit,
    onClose: (Boolean) -> Unit,
) {
    BoxWithConstraints(Modifier.fillMaxSize()) {
        val wide = maxWidth >= WideFrom
        var panelOpen by remember { mutableStateOf(wide) }
        val tabs = figureTabs(figure)
        var tab by remember(figure.choice) { mutableStateOf(tabs.first()) }
        val shown by rememberUpdatedState(figure)
        val reach = with(androidx.compose.ui.platform.LocalDensity.current) { LightReach.toPx() }
        // (the same touches whichever tab is open, so that changing it doesn't end a drag)
        val lightTouches = remember(touches, lighting, reach) { LightTouches(touches, lighting, reach) { shown } }
        val lit = panelOpen && tab == FigureTab.LIGHTS
        Box(Modifier.fillMaxSize().figureTouches(if (lit) lightTouches else touches))
        if (lit) FigureLights(figure) else FigureDots(figure)
        Column(Modifier.fillMaxWidth().then(rememberFrost(0.dp)).background(Pc.Bar).pointerInput(Unit) { detectTapGestures { } }) {
            Row(Modifier.fillMaxWidth().height(FigureBarHeight).padding(horizontal = 14.dp), verticalAlignment = Alignment.CenterVertically) {
                val title = if (figure.choice == null) tr("3D model") else tr("Poser")
                Text(title, color = Pc.PanelTitle, fontSize = 20.sp, fontWeight = FontWeight.Bold, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = if (wide && figure.choice != null) Modifier.padding(end = 16.dp) else Modifier.weight(1f).padding(end = 16.dp))
                if (wide && figure.choice != null) {
                    FigureChoices(figure.choice, busy, onFigure)
                    Spacer(Modifier.weight(1f))
                }
                BarIcon(PcIcons.Undo, tr("Undo"), figure.canUndo, onUndo)
                BarIcon(PcIcons.Redo, tr("Redo"), figure.canRedo, onRedo)
                Spacer(Modifier.width(8.dp))
                Pills {
                    BarPill(tr("Cancel"), lit = false) { onClose(false) }
                    BarPill(tr("Adjust"), lit = panelOpen) { panelOpen = !panelOpen }
                }
                Spacer(Modifier.width(10.dp))
                Box(Modifier.size(44.dp).clip(CircleShape).background(Pc.tinted(Color(0xFF0190FF))).clickable { onClose(true) }, contentAlignment = Alignment.Center) {
                    Icon(PcIcons.DoneTick, contentDescription = tr("Add to the drawing"), tint = Color.White, modifier = Modifier.requiredSize(40.dp))
                }
            }
            if (!wide && figure.choice != null) {
                // (more than a phone is wide: they slide)
                Row(Modifier.align(Alignment.CenterHorizontally).horizontalScroll(rememberScrollState()).padding(start = 10.dp, end = 10.dp, bottom = 10.dp)) { FigureChoices(figure.choice, busy, onFigure) }
            }
        }
        if (panelOpen) {
            val top = FigureBarHeight + if (wide || figure.choice == null) 12.dp else 66.dp
            FigurePanel(
                figure, tabs, tab, { tab = it }, outfit, lighting, weapons, onPreset, onSlide, onLetGo, onMirror, onReset,
                Modifier.align(Alignment.TopEnd).padding(top = top, end = 12.dp).heightIn(max = (maxHeight - top - 12.dp).coerceAtLeast(120.dp)),
            )
        }
        if (hint) {
            Text(
                if (figure.choice == null) tr("Drag to turn it. Two fingers move and resize it.") else if (figure.choice == FigureChoice.WEAPONS) tr("Drag a weapon to move it. Tap one, then drag beside it to turn it alone. Two fingers resize it.") else tr("Drag a hand, a foot or any part to pose it. Drag beside it to turn it. Two fingers move and resize it."),
                color = Pc.MenuInk, fontSize = 14.sp, textAlign = TextAlign.Center,
                modifier = Modifier.align(Alignment.BottomCenter).padding(start = 16.dp, end = 16.dp, bottom = 18.dp).clip(RoundedCornerShape(18.dp)).then(rememberFrost(18.dp)).background(Pc.GlassMenu).padding(horizontal = 16.dp, vertical = 9.dp),
            )
        }
    }
}

/** A dot on each joint, the chosen one's larger and blue. */
@Composable
private fun FigureDots(figure: FigureShown) {
    val accent = Pc.Accent
    Canvas(Modifier.fillMaxSize()) {
        for (d in figure.dots) {
            val r = (if (d.chosen) 7.dp else 4.dp).toPx()
            drawCircle(if (d.chosen) accent else Color.White.copy(alpha = 0.85f), r, Offset(d.x, d.y))
            drawCircle(Color.Black.copy(alpha = 0.45f), r, Offset(d.x, d.y), style = Stroke(1.dp.toPx()))
        }
    }
}

/** A light's own colour, as it is on the screen. */
private fun FigureLight.shade(): Color = Color(0xFF000000 or color.toLong())

/** A disc of its colour where each light is, the chosen one's ringed, and a line to what a spotlight is aimed at. */
@Composable
private fun FigureLights(figure: FigureShown) {
    val accent = Pc.Accent
    val dark = Color.Black.copy(alpha = 0.55f)
    Canvas(Modifier.fillMaxSize()) {
        figure.lights.forEachIndexed { i, l ->
            val chosen = figure.light == i.toUInt()
            val at = Offset(l.x, l.y)
            val r = (if (chosen) 14.dp else 11.dp).toPx()
            val (aimX, aimY) = l.aimX to l.aimY
            if (aimX != null && aimY != null) {
                val aim = Offset(aimX, aimY)
                drawLine(dark, at, aim, 3.5.dp.toPx(), StrokeCap.Round)
                drawLine(if (chosen) accent else Color.White, at, aim, 1.5.dp.toPx(), StrokeCap.Round)
                if (chosen) {
                    drawCircle(dark, 9.dp.toPx(), aim, style = Stroke(4.5.dp.toPx()))
                    drawCircle(accent, 9.dp.toPx(), aim, style = Stroke(2.5.dp.toPx()))
                }
            }
            if (l.kind == FigureLightKind.SUN) {
                for (k in 0 until 8) {
                    val way = Offset(kotlin.math.cos(k * Math.PI / 4).toFloat(), kotlin.math.sin(k * Math.PI / 4).toFloat())
                    drawLine(dark, at + way * (r * 1.4f), at + way * (r * 1.95f), 4.5.dp.toPx(), StrokeCap.Round)
                    drawLine(Color.White, at + way * (r * 1.4f), at + way * (r * 1.95f), 2.5.dp.toPx(), StrokeCap.Round)
                }
            }
            drawCircle(dark, r + 3.dp.toPx(), at)
            drawCircle(if (chosen) accent else Color.White, r + 2.dp.toPx(), at)
            // (one put out is only a ring)
            drawCircle(if (l.on) l.shade() else Color(0xFF3A3A3C), r - 1.dp.toPx(), at)
        }
    }
}

/** Buttons together in one capsule. */
@Composable
private fun Pills(content: @Composable () -> Unit) {
    Row(Modifier.height(43.dp).clip(CircleShape).background(Pc.ActionsGroup).border(1.dp, Pc.GlassMenuEdge, CircleShape)) { content() }
}

@Composable
private fun BarPill(label: String, lit: Boolean, enabled: Boolean = true, onClick: () -> Unit) {
    Box(
        Modifier.height(43.dp).padding(2.dp).clip(CircleShape).background(if (lit) Pc.Accent else Color.Transparent).clickable(enabled = enabled, onClick = onClick).padding(horizontal = 13.dp),
        contentAlignment = Alignment.Center,
    ) { Text(label, color = if (lit) Color.White else Pc.ActionsRow, fontSize = 16.sp, maxLines = 1) }
}

@Composable
private fun BarIcon(icon: ImageVector, label: String, enabled: Boolean, onClick: () -> Unit) {
    Box(Modifier.size(44.dp).clip(CircleShape).clickable(enabled = enabled, onClick = onClick), contentAlignment = Alignment.Center) {
        Icon(icon, contentDescription = label, tint = if (enabled) Pc.ActionsRow else Pc.ActionsRow.copy(alpha = 0.35f), modifier = Modifier.requiredSize(48.dp))
    }
}

@Composable
private fun FigureChoices(chosen: FigureChoice?, busy: Boolean, onFigure: (FigureChoice) -> Unit) {
    Pills { for ((choice, name) in figureNames()) BarPill(name, lit = choice == chosen, enabled = !busy) { onFigure(choice) } }
}

@Composable
private fun Heading(text: String) {
    Text(text, color = Pc.SlideLabel, fontSize = 14.sp, fontWeight = FontWeight.Medium, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(start = 6.dp, top = 12.dp, bottom = 6.dp))
}

@Composable
private fun Chip(label: String, lit: Boolean = false, enabled: Boolean = true, onClick: () -> Unit) {
    Box(Modifier.height(36.dp).clip(CircleShape).background(if (lit) Pc.Accent else Pc.SliderRest.copy(alpha = 0.55f)).clickable(enabled = enabled, onClick = onClick).padding(horizontal = 13.dp), contentAlignment = Alignment.Center) {
        Text(label, color = if (lit) Color.White else Pc.PanelTitle.copy(alpha = if (enabled) 1f else 0.4f), fontSize = 15.sp, maxLines = 1)
    }
}

/** Chips in as many rows as they need. */
@Composable
private fun Chips(content: @Composable () -> Unit) {
    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) { content() }
}

/** The parts of the Poser's panel. */
private enum class FigureTab { POSE, BODY, LIGHTS, WEAPONS }

private fun figureTabs(figure: FigureShown): List<FigureTab> = buildList {
    if (figure.choice == FigureChoice.WEAPONS) add(FigureTab.WEAPONS)
    add(FigureTab.POSE)
    if (figure.build != null) add(FigureTab.BODY)
    add(FigureTab.LIGHTS)
    if (figure.places.isNotEmpty() && figure.choice != FigureChoice.WEAPONS) add(FigureTab.WEAPONS)
}

/** Colours a light is often given, by name. */
private fun lightColors(): List<Pair<Long, String>> = listOf(
    0xFFFDFA to tr("White"), 0xFFD9A8 to tr("Warm white"), 0xFF9E54 to tr("Orange"), 0xFF3B30 to tr("Red"), 0xFF2EAA to tr("Pink"),
    0xA05CFF to tr("Purple"), 0x3C64FF to tr("Blue"), 0x20BEFF to tr("Light blue"), 0x2EE6A8 to tr("Mint"), 0x6BE03A to tr("Green"),
).map { (c, name) -> c.toLong() to name }

/** The chosen light's colour: a few to pick, then its hue and how strong that is, dragged. */
@Composable
private fun LightColor(light: FigureLight, onColor: (UInt) -> Unit, onLetGo: () -> Unit) {
    val hsv = FloatArray(3).also { android.graphics.Color.colorToHSV(light.color.toInt(), it) }
    // (white has no hue of its own: the one last dragged is kept)
    var hue by remember { mutableStateOf(hsv[0]) }
    if (hsv[1] > 0.03f && kotlin.math.abs(hsv[0] - hue) > 1.5f) hue = hsv[0]
    fun of(hue: Float, strong: Float): UInt = (android.graphics.Color.HSVToColor(floatArrayOf(hue.coerceIn(0f, 359.9f), strong, 1f)) and 0xFFFFFF).toUInt()
    FlowRow(horizontalArrangement = Arrangement.spacedBy(9.dp), verticalArrangement = Arrangement.spacedBy(9.dp), modifier = Modifier.padding(horizontal = 6.dp)) {
        for ((color, name) in lightColors()) {
            val chosen = light.color.toLong() == color
            Box(
                Modifier.size(44.dp).clip(CircleShape).background(Color(0xFF000000 or color)).border(if (chosen) 3.dp else 1.dp, if (chosen) Pc.Accent else Pc.GlassMenuEdge, CircleShape)
                    .clickable(onClickLabel = name) { onColor(color.toUInt()); onLetGo() }.semantics { contentDescription = name },
            )
        }
    }
    Spacer(Modifier.height(10.dp))
    val rainbow = (0..6).map { Color.hsv((it * 60f).coerceAtMost(359.9f), 1f, 1f) }
    ColorStrip(tr("Hue"), hue / 360f, rainbow, onLetGo) { at ->
        hue = at * 359.9f
        onColor(of(hue, hsv[1].coerceAtLeast(0.35f)))
    }
    ColorStrip(tr("Colour strength"), hsv[1], listOf(Color.White, Color.hsv(hue.coerceIn(0f, 359.9f), 1f, 1f)), onLetGo) { at -> onColor(of(hue, at)) }
}

/** A strip of colours with a ring at [value], put where the finger is. */
@Composable
private fun ColorStrip(label: String, value: Float, colors: List<Color>, onLetGo: () -> Unit, onChange: (Float) -> Unit) {
    val change by rememberUpdatedState(onChange)
    val letGo by rememberUpdatedState(onLetGo)
    Canvas(
        Modifier.fillMaxWidth().height(44.dp).semantics { contentDescription = label }.pointerInput(Unit) {
            val edge = 14.dp.toPx()
            fun at(x: Float) = ((x - edge) / (size.width - 2 * edge)).coerceIn(0f, 1f)
            awaitEachGesture {
                val down = awaitFirstDown()
                val drag = awaitHorizontalTouchSlopOrCancellation(down.id) { c, _ -> c.consume() }
                if (drag == null) {
                    // a tap; a finger gone up or down scrolls the panel
                    val up = currentEvent.changes.firstOrNull { it.id == down.id }
                    if (up != null && !up.pressed && !up.isConsumed) { change(at(up.position.x)); letGo() }
                    return@awaitEachGesture
                }
                change(at(drag.position.x))
                horizontalDrag(drag.id) { c ->
                    change(at(c.position.x))
                    c.consume()
                }
                letGo()
            }
        },
    ) {
        val edge = 14.dp.toPx()
        val (y, thick) = size.height / 2f to 14.dp.toPx()
        drawLine(androidx.compose.ui.graphics.Brush.horizontalGradient(colors, edge, size.width - edge), Offset(edge, y), Offset(size.width - edge, y), thick, StrokeCap.Round)
        val x = edge + (size.width - 2 * edge) * value.coerceIn(0f, 1f)
        drawCircle(Color.Black.copy(alpha = 0.35f), 12.dp.toPx(), Offset(x, y), style = Stroke(5.dp.toPx()))
        drawCircle(Color.White, 12.dp.toPx(), Offset(x, y), style = Stroke(3.dp.toPx()))
    }
}

/** The lights: some to begin from, each there is, and the chosen one's colour and sliders. */
@Composable
private fun LightsTab(figure: FigureShown, lighting: FigureLighting, onSlide: (UInt, Float) -> Unit, onLetGo: () -> Unit) {
    Heading(tr("Ready lighting"))
    Chips { for (p in figure.lightPresets) Chip(p.label) { lighting.preset(p.key) } }
    Heading(tr("Lights"))
    Chips {
        figure.lights.forEachIndexed { i, l ->
            val chosen = figure.light == i.toUInt()
            Row(
                Modifier.height(36.dp).clip(CircleShape).background(if (chosen) Pc.Accent else Pc.SliderRest.copy(alpha = 0.55f)).clickable { lighting.choose(i.toUInt()) }.padding(start = 9.dp, end = 13.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Box(Modifier.size(18.dp).clip(CircleShape).background(if (l.on) l.shade() else Color.Transparent).border(1.5.dp, Color.White, CircleShape))
                Spacer(Modifier.width(7.dp))
                Text(l.label, color = if (chosen) Color.White else Pc.PanelTitle, fontSize = 15.sp, maxLines = 1)
            }
        }
    }
    Heading(tr("Add a light"))
    Chips { for (k in figure.lightKinds) Chip("+ ${k.label}", enabled = figure.lightRoom) { lighting.add(k.kind) } }
    val index = figure.light
    val chosen = index?.let { figure.lights.getOrNull(it.toInt()) }
    if (index != null && chosen != null) {
        Heading(chosen.label)
        Chips {
            Chip(if (chosen.on) tr("On") else tr("Off"), lit = chosen.on) { lighting.switch(index, !chosen.on) }
            Chip(tr("Remove")) { lighting.remove() }
        }
        Heading(tr("Colour"))
        // (each light its own)
        androidx.compose.runtime.key(index) { LightColor(chosen, lighting::color, onLetGo) }
        Spacer(Modifier.height(10.dp))
        Sliders(figure.lightSliders, onSlide, onLetGo)
    }
    Text(tr("Drag a light over the drawing to move it."), color = Pc.SlideLabel, fontSize = 13.sp, modifier = Modifier.padding(start = 6.dp, end = 6.dp, top = 10.dp))
}

private fun placeName(place: WeaponPlace): String = when (place) {
    WeaponPlace.RIGHT_HAND -> tr("Right hand")
    WeaponPlace.LEFT_HAND -> tr("Left hand")
    WeaponPlace.LOOSE -> tr("On its own")
}

/** Sliders in one rounded group. */
@Composable
private fun Sliders(sliders: List<FigureSlider>, onSlide: (UInt, Float) -> Unit, onLetGo: () -> Unit) {
    Column(Modifier.clip(RoundedCornerShape(14.dp)).background(Pc.ActionsGroup).padding(vertical = 5.dp)) {
        for (s in sliders) {
            // (each slider its own, though the part chosen changes under it)
            androidx.compose.runtime.key(s.id) {
                FigureSliderRow(s, onLetGo) { onSlide(s.id, it) }
            }
        }
    }
}

/** One slider: its name and value over its track, moved by as far as the finger goes. */
@Composable
private fun FigureSliderRow(slider: FigureSlider, onLetGo: () -> Unit, onChange: (Float) -> Unit) {
    val change by rememberUpdatedState(onChange)
    val letGo by rememberUpdatedState(onLetGo)
    val now by rememberUpdatedState(slider.value)
    Column(
        Modifier.fillMaxWidth().height(54.dp).pointerInput(Unit) {
            awaitEachGesture {
                val down = awaitFirstDown()
                // (up and down still scrolls the panel)
                val drag = awaitHorizontalTouchSlopOrCancellation(down.id) { c, _ -> c.consume() } ?: return@awaitEachGesture
                var at = now
                var last = drag.position.x
                horizontalDrag(drag.id) { c ->
                    at = (at + (c.position.x - last) / (size.width - 32.dp.toPx())).coerceIn(0f, 1f)
                    last = c.position.x
                    change(at)
                    c.consume()
                }
                letGo()
            }
        }.padding(horizontal = 14.dp),
        verticalArrangement = Arrangement.Center,
    ) {
        Row {
            Text(slider.label, color = Pc.SlideLabel, fontSize = 15.sp, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
            Text(slider.shown, color = Pc.SlideValue, fontSize = 15.sp, maxLines = 1)
        }
        val (track, filled) = Pc.SlideTrack to Pc.Accent
        Canvas(Modifier.fillMaxWidth().height(18.dp)) {
            val (y, r) = size.height / 2f to 6.5.dp.toPx()
            val x = r + (size.width - 2 * r) * slider.value.coerceIn(0f, 1f)
            val thick = 3.dp.toPx()
            drawLine(track, Offset(r, y), Offset(size.width - r, y), thick, StrokeCap.Round)
            drawLine(filled, Offset(r, y), Offset(x, y), thick, StrokeCap.Round)
            drawCircle(Color.White, r, Offset(x, y))
        }
    }
}

@Composable
private fun FigurePanel(
    figure: FigureShown,
    tabs: List<FigureTab>,
    picked: FigureTab,
    onTab: (FigureTab) -> Unit,
    outfit: FigureOutfit,
    lighting: FigureLighting,
    weapons: List<FigureWeaponGroup>,
    onPreset: (String) -> Unit,
    onSlide: (UInt, Float) -> Unit,
    onLetGo: () -> Unit,
    onMirror: () -> Unit,
    onReset: () -> Unit,
    modifier: Modifier,
) {
    // which kind of weapon is looked through, and where the next one goes
    var group by remember { mutableStateOf(0) }
    var place by remember(figure.choice) { mutableStateOf(figure.places.firstOrNull() ?: WeaponPlace.LOOSE) }
    Popover(FigurePanelWidth, 0.dp, modifier.pointerInput(Unit) { detectTapGestures { } }, corner = 24.dp, side = ArrowSide.NONE) {
        if (tabs.size > 1) {
            Row(Modifier.fillMaxWidth().padding(start = 12.dp, end = 12.dp, top = 12.dp).height(38.dp).clip(CircleShape).background(Pc.ActionsGroup).padding(2.dp)) {
                for (tab in tabs) {
                    val lit = tab == picked
                    val name = when (tab) {
                        FigureTab.POSE -> if (figure.presets.isEmpty()) tr("View") else tr("Pose")
                        FigureTab.BODY -> tr("Shape")
                        FigureTab.LIGHTS -> tr("Lights")
                        FigureTab.WEAPONS -> tr("Weapons")
                    }
                    Box(Modifier.weight(1f).height(34.dp).clip(CircleShape).background(if (lit) Pc.Accent else Color.Transparent).clickable { onTab(tab) }, contentAlignment = Alignment.Center) {
                        Text(name, color = if (lit) Color.White else Pc.ActionsRow, fontSize = 14.sp, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(horizontal = 3.dp))
                    }
                }
            }
        }
        // (each part from its own top)
        val scroll = androidx.compose.runtime.key(picked) { rememberScrollState() }
        Column(Modifier.weight(1f, fill = false).kineticVerticalScroll(scroll).padding(start = 12.dp, end = 12.dp, bottom = 14.dp)) {
            val part = figure.part.takeIf { picked != FigureTab.LIGHTS }
            if (part != null && figure.partSliders.isNotEmpty()) {
                Heading(part)
                Sliders(figure.partSliders, onSlide, onLetGo)
            }
            if (picked != FigureTab.LIGHTS) figure.weapon?.let { WeaponActs(it.place, figure, outfit) }
            when (picked) {
                FigureTab.POSE -> {
                    if (figure.presets.isNotEmpty()) {
                        Heading(tr("Poses"))
                        Chips { for (p in figure.presets) Chip(p.label) { onPreset(p.key) } }
                    }
                    Heading(tr("View"))
                    Sliders(figure.viewSliders, onSlide, onLetGo)
                }
                FigureTab.BODY -> {
                    Heading(tr("Body type"))
                    Chips {
                        for (b in figure.builds) Chip(b.label, lit = b.build == figure.build) { outfit.build(b.build) }
                    }
                    if (figure.surfaces.size > 1) {
                        Heading(tr("Surface"))
                        Chips { for (f in figure.surfaces) Chip(f.label, lit = f.surface == figure.surface) { outfit.surface(f.surface) } }
                    }
                    for (g in figure.buildGroups) {
                        Heading(g.label)
                        Sliders(g.sliders, onSlide, onLetGo)
                    }
                }
                FigureTab.LIGHTS -> LightsTab(figure, lighting, onSlide, onLetGo)
                FigureTab.WEAPONS -> {
                    if (figure.places.size > 1) {
                        Heading(tr("Add to"))
                        Chips { for (p in figure.places) Chip(placeName(p), lit = p == place) { place = p } }
                    }
                    Heading(tr("Kind"))
                    Chips { weapons.forEachIndexed { i, g -> Chip(g.label, lit = i == group) { group = i } } }
                    weapons.getOrNull(group)?.let { g ->
                        Heading(g.label)
                        // (a hand that is full takes another in its place)
                        Chips { for (w in g.weapons) Chip(w.label, enabled = figure.weaponRoom || place != WeaponPlace.LOOSE) { outfit.addWeapon(w.key, place) } }
                    }
                }
            }
            Spacer(Modifier.height(12.dp))
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                if (picked == FigureTab.BODY) {
                    if (figure.buildGroups.isNotEmpty()) Chip(tr("Reset shape")) { outfit.buildReset() }
                } else if (picked == FigureTab.LIGHTS) {
                    Chip(tr("Shadows"), lit = figure.shadows) { lighting.shadows(!figure.shadows) }
                } else {
                    if (figure.dots.isNotEmpty()) Chip(tr("Mirror")) { onMirror() }
                    Chip(tr("Reset")) { onReset() }
                }
            }
        }
    }
}

/** What can be done with the weapon chosen. */
@Composable
private fun WeaponActs(at: WeaponPlace, figure: FigureShown, outfit: FigureOutfit) {
    if (at == WeaponPlace.LOOSE) {
        Text(
            tr("Drag it to move it. Drag beside it to turn it. Two fingers resize it. Tap beside it when you are done."),
            color = Pc.SlideLabel, fontSize = 13.sp, modifier = Modifier.padding(start = 6.dp, end = 6.dp, top = 8.dp),
        )
    }
    Spacer(Modifier.height(10.dp))
    Chips {
        if (figure.places.size > 1) for (p in figure.places) Chip(placeName(p), lit = p == at) { outfit.placeWeapon(p) }
        Chip(tr("Turn around")) { outfit.flipWeapon() }
        Chip(tr("Copy"), enabled = figure.weaponRoom) { outfit.copyWeapon() }
        Chip(tr("Remove")) { outfit.removeWeapon() }
    }
}
