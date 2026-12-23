package io.github.artcraftandroid.procraft.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import io.github.artcraftandroid.procraft.canvas.CanvasViewModel
import io.github.artcraftandroid.procraft.tr

/**
 * What moves a model, at the foot of the canvas: tilting the device, or a finger dragged across it.
 * Only over a model that can be painted on now, on a device that can tell its tilt.
 */
@Composable
fun ModelTurnSwitch(vm: CanvasViewModel, modifier: Modifier) {
    val busy = vm.barsHidden || vm.selecting || vm.transforming || vm.recoloring || vm.adjustment != null
    if (!vm.modelOpen || vm.modelFlat || vm.lightingStudioOpen || busy || !vm.tiltWorks) return
    Row(
        modifier.padding(bottom = 16.dp).clip(CircleShape).then(rememberFrost(21.dp)).background(Pc.GlassMenu).padding(3.dp).selectableGroup(),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Half(PcIcons.TiltView, tr("Tilt"), chosen = vm.modelTilts) { vm.changeModelTilts(true) }
        Half(PcIcons.FingerTurn, tr("Finger"), chosen = !vm.modelTilts) { vm.changeModelTilts(false) }
    }
}

@Composable
private fun Half(icon: ImageVector, label: String, chosen: Boolean, onClick: () -> Unit) {
    val ink = if (chosen) Color.White else Pc.MenuInk
    Row(
        Modifier.height(36.dp).clip(CircleShape).background(if (chosen) Pc.Accent else Color.Transparent)
            .selectable(chosen, role = Role.RadioButton, onClick = onClick).padding(horizontal = 14.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(icon, contentDescription = null, tint = ink, modifier = Modifier.size(20.dp))
        Text(label, color = ink, fontSize = 14.sp, maxLines = 1, modifier = Modifier.padding(start = 6.dp))
    }
}
