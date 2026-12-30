use std::time::{Duration, Instant};
use tuff_math::physics::MoveInput;
use tuff_math::raycast::{look_vector, raycast_aabb, raycast_blocks};
use tuff_protocol::packets::{
    ClientboundPacket, encode_animation_swing, encode_block_placement, encode_entity_action,
    encode_keep_alive, encode_player_digging, encode_player_pos_look, encode_resource_pack_status,
    encode_use_entity_attack,
};
use tuff_world::chunk::is_solid_block;
use tuff_world::player_state::RemotePlayer;
use winit::keyboard::KeyCode;

use crate::app::TuffApp;

pub fn handle_left_click_in_game(app: &mut TuffApp) {
    if !app.has_spawned || app.chat_open {
        return;
    }
    let origin = [
        app.physics.x,
        app.physics.y + app.physics.eye_height(),
        app.physics.z,
    ];
    let dir = look_vector(app.physics.yaw, app.physics.pitch);

    // 1.8.9 exact 3.0-block entity reach check first
    let mut best_entity: Option<(i32, f64)> = None;
    for (&eid, rp) in &app.client_state.remote_players {
        if let Some(d) = raycast_aabb(origin, dir, 3.0, rp.bounding_box().expand(0.1, 0.1, 0.1))
            && best_entity.is_none_or(|(_, bd)| d < bd)
        {
            best_entity = Some((eid, d));
        }
    }

    if let Some(conn) = &mut app.conn {
        let (aid, apayload) = encode_animation_swing();
        let _ = conn.send_packet(aid, &apayload);
        if let Some((eid, _)) = best_entity {
            let (uid, upayload) = encode_use_entity_attack(eid);
            let _ = conn.send_packet(uid, &upayload);
            return;
        }
        let world = &app.world;
        if let Some(hit) = raycast_blocks(origin, dir, 4.5, |x, y, z| {
            is_solid_block(world.get_block(x, y, z) >> 4)
        }) {
            let (did0, dp0) = encode_player_digging(0, hit.x, hit.y, hit.z, hit.face);
            let _ = conn.send_packet(did0, &dp0);
            let (did2, dp2) = encode_player_digging(2, hit.x, hit.y, hit.z, hit.face);
            let _ = conn.send_packet(did2, &dp2);
        }
    }
}

pub fn handle_right_click_in_game(app: &mut TuffApp) {
    if !app.has_spawned || app.chat_open {
        return;
    }
    let origin = [
        app.physics.x,
        app.physics.y + app.physics.eye_height(),
        app.physics.z,
    ];
    let dir = look_vector(app.physics.yaw, app.physics.pitch);
    let world = &app.world;
    if let Some(hit) = raycast_blocks(origin, dir, 4.5, |x, y, z| {
        is_solid_block(world.get_block(x, y, z) >> 4)
    }) && let Some(conn) = &mut app.conn
    {
        let (pid, payload) = encode_block_placement(hit.x, hit.y, hit.z, hit.face);
        let _ = conn.send_packet(pid, &payload);
    }
}

pub fn tick_in_game(app: &mut TuffApp) {
    let now = Instant::now();
    let dt = now.duration_since(app.last_tick_time);
    app.last_tick_time = now;
    app.tick_accum += dt.min(Duration::from_millis(250));

    let mut disconnect_reason: Option<String> = None;
    let mut pending_packets = Vec::new();
    if let Some(conn) = &mut app.conn {
        for _ in 0..128 {
            match conn.try_read_play_packet() {
                Ok(Some(pkt)) => pending_packets.push(pkt),
                Ok(None) => break,
                Err(e) => {
                    disconnect_reason = Some(e);
                    break;
                }
            }
        }
    }

    for pkt in pending_packets {
        match pkt {
            ClientboundPacket::KeepAlive(id) => {
                if let Some(conn) = &mut app.conn {
                    let (pid, payload) = encode_keep_alive(id);
                    let _ = conn.send_packet(pid, &payload);
                }
            }
            ClientboundPacket::JoinGame { entity_id, .. } => {
                app.client_state.local_entity_id = entity_id;
            }
            ClientboundPacket::ChatMessage { json, .. } => {
                app.client_state.push_chat_json(&json);
            }
            ClientboundPacket::UpdateHealth { health, food, .. } => {
                app.client_state.health = health;
                app.client_state.food = food;
            }
            ClientboundPacket::HeldItemChange(slot) => {
                if (0..9).contains(&slot) {
                    app.client_state.held_slot = slot as usize;
                }
            }
            ClientboundPacket::PlayerPositionLook {
                x, y, z, yaw, pitch, flags,
            } => {
                app.physics.x = if (flags & 0x01) != 0 { app.physics.x + x } else { x };
                app.physics.y = if (flags & 0x02) != 0 { app.physics.y + y } else { y };
                app.physics.z = if (flags & 0x04) != 0 { app.physics.z + z } else { z };
                app.physics.yaw = if (flags & 0x10) != 0 { app.physics.yaw + yaw } else { yaw };
                app.physics.pitch = if (flags & 0x08) != 0 { app.physics.pitch + pitch } else { pitch };
                app.physics.prev_x = app.physics.x;
                app.physics.prev_y = app.physics.y;
                app.physics.prev_z = app.physics.z;
                app.physics.motion_x = 0.0;
                app.physics.motion_y = 0.0;
                app.physics.motion_z = 0.0;
                app.has_spawned = true;
                if let Some(conn) = &mut app.conn {
                    let (pid, payload) = encode_player_pos_look(
                        app.physics.x, app.physics.y, app.physics.z,
                        app.physics.yaw, app.physics.pitch, false,
                    );
                    let _ = conn.send_packet(pid, &payload);
                }
            }
            ClientboundPacket::SpawnPlayer {
                entity_id, uuid, x, y, z, yaw, pitch,
            } => {
                app.client_state.remote_players.insert(
                    entity_id,
                    RemotePlayer {
                        entity_id, uuid, x, y, z,
                        prev_x: x, prev_y: y, prev_z: z,
                        yaw, pitch, hurt_ticks: 0,
                    },
                );
            }
            ClientboundPacket::DestroyEntities(ids) => {
                for id in ids {
                    app.client_state.remote_players.remove(&id);
                }
            }
            ClientboundPacket::EntityRelMove { entity_id, dx, dy, dz } => {
                if let Some(rp) = app.client_state.remote_players.get_mut(&entity_id) {
                    rp.prev_x = rp.x;
                    rp.prev_y = rp.y;
                    rp.prev_z = rp.z;
                    rp.x += dx;
                    rp.y += dy;
                    rp.z += dz;
                }
            }
            ClientboundPacket::EntityLook { entity_id, yaw, pitch } => {
                if let Some(rp) = app.client_state.remote_players.get_mut(&entity_id) {
                    rp.yaw = yaw;
                    rp.pitch = pitch;
                }
            }
            ClientboundPacket::EntityLookAndRelMove {
                entity_id, dx, dy, dz, yaw, pitch,
            } => {
                if let Some(rp) = app.client_state.remote_players.get_mut(&entity_id) {
                    rp.prev_x = rp.x;
                    rp.prev_y = rp.y;
                    rp.prev_z = rp.z;
                    rp.x += dx;
                    rp.y += dy;
                    rp.z += dz;
                    rp.yaw = yaw;
                    rp.pitch = pitch;
                }
            }
            ClientboundPacket::EntityTeleport {
                entity_id, x, y, z, yaw, pitch,
            } => {
                if let Some(rp) = app.client_state.remote_players.get_mut(&entity_id) {
                    rp.prev_x = rp.x;
                    rp.prev_y = rp.y;
                    rp.prev_z = rp.z;
                    rp.x = x;
                    rp.y = y;
                    rp.z = z;
                    rp.yaw = yaw;
                    rp.pitch = pitch;
                }
            }
            ClientboundPacket::EntityStatus { entity_id, status } => {
                if status == 2
                    && let Some(rp) = app.client_state.remote_players.get_mut(&entity_id)
                {
                    rp.hurt_ticks = 10;
                }
            }
            ClientboundPacket::ChunkData(col) => {
                app.world.apply_chunk_column(
                    col.chunk_x, col.chunk_z, col.continuous, col.primary_bit_mask, &col.data,
                );
            }
            ClientboundPacket::MapChunkBulk { columns, .. } => {
                for col in columns {
                    app.world.apply_chunk_column(
                        col.chunk_x, col.chunk_z, col.continuous, col.primary_bit_mask, &col.data,
                    );
                }
            }
            ClientboundPacket::BlockChange { x, y, z, block_state } => {
                app.world.set_block(x, y, z, block_state as u16);
            }
            ClientboundPacket::MultiBlockChange { chunk_x, chunk_z, records } => {
                let bx = chunk_x * 16;
                let bz = chunk_z * 16;
                for (lx, y, lz, state) in records {
                    app.world.set_block(bx + lx as i32, y as i32, bz + lz as i32, state as u16);
                }
            }
            ClientboundPacket::SoundEffect { name, volume, .. } => {
                if let Some(lib) = &app.sound_library
                    && let Some(path) = lib.resolve(&name)
                {
                    app.sound_engine
                        .play_ogg(path, volume * app.options.master_volume);
                }
            }
            ClientboundPacket::SetSlot { window_id, slot, item } => {
                if window_id == 0 && (0..45).contains(&slot) {
                    app.client_state.inventory[slot as usize] = item;
                }
            }
            ClientboundPacket::WindowItems { window_id, items } => {
                if window_id == 0 {
                    for (i, item) in items.into_iter().take(45).enumerate() {
                        app.client_state.inventory[i] = item;
                    }
                }
            }
            ClientboundPacket::PlayerListItem(actions) => {
                app.client_state.apply_tab_actions(actions);
            }
            ClientboundPacket::ScoreboardObjective { name, mode, value } => {
                if mode == 1 {
                    app.client_state.scoreboard.objectives.remove(&name);
                } else {
                    app.client_state.scoreboard.objectives.insert(name, value);
                }
            }
            ClientboundPacket::UpdateScore { item_name, action, score_name, value } => {
                let entry = app.client_state.scoreboard.scores.entry(score_name).or_default();
                if action == 1 {
                    entry.remove(&item_name);
                } else {
                    entry.insert(item_name, value);
                }
            }
            ClientboundPacket::DisplayScoreboard { position, score_name } => {
                if position == 1 {
                    app.client_state.scoreboard.sidebar_objective = if score_name.is_empty() {
                        None
                    } else {
                        Some(score_name)
                    };
                }
            }
            ClientboundPacket::ResourcePackSend { hash, .. } => {
                if let Some(conn) = &mut app.conn {
                    let (id3, p3) = encode_resource_pack_status(&hash, 3);
                    let _ = conn.send_packet(id3, &p3);
                }
            }
            ClientboundPacket::Disconnect(reason) => {
                disconnect_reason = Some(format!("Disconnected: {reason}"));
                break;
            }
            _ => {}
        }
    }

    if let Some(reason) = disconnect_reason {
        app.disconnect_to_multiplayer(Some(reason));
        return;
    }

    let tick_dur = Duration::from_millis(50);
    while app.tick_accum >= tick_dur {
        app.tick_accum -= tick_dur;
        if !app.has_spawned {
            continue;
        }

        for rp in app.client_state.remote_players.values_mut() {
            if rp.hurt_ticks > 0 {
                rp.hurt_ticks -= 1;
            }
        }

        let (mut forward, mut strafe) = (0.0f32, 0.0f32);
        let (mut jump, mut sneak, mut sprint) = (false, false, false);
        if !app.chat_open {
            if app.pressed_keys.contains(&KeyCode::KeyW) {
                forward += 1.0;
            }
            if app.pressed_keys.contains(&KeyCode::KeyS) {
                forward -= 1.0;
            }
            if app.pressed_keys.contains(&KeyCode::KeyA) {
                strafe += 1.0;
            }
            if app.pressed_keys.contains(&KeyCode::KeyD) {
                strafe -= 1.0;
            }
            jump = app.pressed_keys.contains(&KeyCode::Space);
            sneak = app.pressed_keys.contains(&KeyCode::ShiftLeft);
            sprint = app.pressed_keys.contains(&KeyCode::ControlLeft);
        }

        let prev_sprint = app.physics.is_sprinting;
        let prev_sneak = app.physics.is_sneaking;
        let input = MoveInput { forward, strafe, jump, sneak, sprint };
        let world = &app.world;
        app.physics.tick_movement(input, |bb| world.collect_block_aabbs(bb));

        if let Some(conn) = &mut app.conn {
            if app.physics.is_sprinting != prev_sprint {
                let act = if app.physics.is_sprinting { 3 } else { 4 };
                let (aid, ap) = encode_entity_action(app.client_state.local_entity_id, act);
                let _ = conn.send_packet(aid, &ap);
            }
            if app.physics.is_sneaking != prev_sneak {
                let act = if app.physics.is_sneaking { 0 } else { 1 };
                let (aid, ap) = encode_entity_action(app.client_state.local_entity_id, act);
                let _ = conn.send_packet(aid, &ap);
            }
            let (pid, payload) = encode_player_pos_look(
                app.physics.x, app.physics.y, app.physics.z,
                app.physics.yaw, app.physics.pitch, app.physics.on_ground,
            );
            let _ = conn.send_packet(pid, &payload);
        }
    }
}
