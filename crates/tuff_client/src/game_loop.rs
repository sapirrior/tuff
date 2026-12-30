use std::time::{Duration, Instant};
use tuff_math::physics::MoveInput;
use tuff_protocol::packets::{ClientboundPacket, encode_keep_alive, encode_player_pos_look};
use winit::keyboard::KeyCode;

use crate::app::TuffApp;

pub fn tick_in_game(app: &mut TuffApp) {
    let now = Instant::now();
    let dt = now.duration_since(app.last_tick_time);
    app.last_tick_time = now;
    app.tick_accum += dt.min(Duration::from_millis(250));

    let mut disconnect_reason: Option<String> = None;
    if let Some(conn) = &mut app.conn {
        for _ in 0..128 {
            match conn.try_read_play_packet() {
                Ok(Some(pkt)) => match pkt {
                    ClientboundPacket::KeepAlive(id) => {
                        let (pid, payload) = encode_keep_alive(id);
                        let _ = conn.send_packet(pid, &payload);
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
                        let (pid, payload) = encode_player_pos_look(
                            app.physics.x, app.physics.y, app.physics.z,
                            app.physics.yaw, app.physics.pitch, false,
                        );
                        let _ = conn.send_packet(pid, &payload);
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
                    ClientboundPacket::Disconnect(reason) => {
                        disconnect_reason = Some(format!("Disconnected: {reason}"));
                        break;
                    }
                    _ => {}
                },
                Ok(None) => break,
                Err(e) => {
                    disconnect_reason = Some(e);
                    break;
                }
            }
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

        let mut forward = 0.0f32;
        let mut strafe = 0.0f32;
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

        let input = MoveInput {
            forward,
            strafe,
            jump: app.pressed_keys.contains(&KeyCode::Space),
            sneak: app.pressed_keys.contains(&KeyCode::ShiftLeft),
            sprint: app.pressed_keys.contains(&KeyCode::ControlLeft),
        };

        let world = &app.world;
        app.physics.tick_movement(input, |bb| world.collect_block_aabbs(bb));

        if let Some(conn) = &mut app.conn {
            let (pid, payload) = encode_player_pos_look(
                app.physics.x, app.physics.y, app.physics.z,
                app.physics.yaw, app.physics.pitch, app.physics.on_ground,
            );
            let _ = conn.send_packet(pid, &payload);
        }
    }
}
