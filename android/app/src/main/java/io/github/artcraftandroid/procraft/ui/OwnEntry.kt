package io.github.artcraftandroid.procraft.ui

import androidx.compose.runtime.Composable
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.snapshots.SnapshotStateMap

/**
 * What the map holds at [key], for one row of a list: the row is made again only when its own entry changes. Read
 * straight from the map, every row showing was made again as any one's picture arrived, so a list scrolled over
 * pictures still being drawn made all its rows again several times over.
 */
@Composable
internal fun <K, V> SnapshotStateMap<K, V>.own(key: K): V? {
    val entry by remember(this, key) { derivedStateOf { this[key] } }
    return entry
}
