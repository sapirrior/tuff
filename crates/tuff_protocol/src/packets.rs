use crate::codec::{PacketReader, PacketWriter};

pub const PROTOCOL_VERSION_1_8_9: i32 = 47;

#[derive(Debug, Clone)]
pub struct ChunkColumnData {
    pub chunk_x: i32,
    pub chunk_z: i32,
    pub continuous: bool,
    pub primary_bit_mask: u16,
    pub data: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct SlotItem {
    pub item_id: i16,
    pub count: u8,
    pub damage: i16,
}

#[derive(Debug, Clone)]
pub enum PlayerListAction {
    Add {
        uuid: [u8; 16],
        name: String,
        gamemode: i32,
        ping: i32,
        display_name: Option<String>,
    },
    UpdateGamemode {
        uuid: [u8; 16],
        gamemode: i32,
    },
    UpdateLatency {
        uuid: [u8; 16],
        ping: i32,
    },
    UpdateDisplayName {
        uuid: [u8; 16],
        display_name: Option<String>,
    },
    Remove {
        uuid: [u8; 16],
    },
}

#[derive(Debug, Clone)]
pub enum ClientboundPacket {
    KeepAlive(i32),
    JoinGame {
        entity_id: i32,
        gamemode: u8,
        dimension: i8,
    },
    ChatMessage {
        json: String,
        position: u8,
    },
    UpdateHealth {
        health: f32,
        food: i32,
        saturation: f32,
    },
    PlayerPositionLook {
        x: f64,
        y: f64,
        z: f64,
        yaw: f32,
        pitch: f32,
        flags: u8,
    },
    HeldItemChange(i8),
    SpawnPlayer {
        entity_id: i32,
        uuid: [u8; 16],
        x: f64,
        y: f64,
        z: f64,
        yaw: f32,
        pitch: f32,
    },
    EntityVelocity {
        entity_id: i32,
        vx: f64,
        vy: f64,
        vz: f64,
    },
    DestroyEntities(Vec<i32>),
    EntityRelMove {
        entity_id: i32,
        dx: f64,
        dy: f64,
        dz: f64,
    },
    EntityLook {
        entity_id: i32,
        yaw: f32,
        pitch: f32,
    },
    EntityLookAndRelMove {
        entity_id: i32,
        dx: f64,
        dy: f64,
        dz: f64,
        yaw: f32,
        pitch: f32,
    },
    EntityTeleport {
        entity_id: i32,
        x: f64,
        y: f64,
        z: f64,
        yaw: f32,
        pitch: f32,
    },
    EntityStatus {
        entity_id: i32,
        status: u8,
    },
    ChunkData(ChunkColumnData),
    MultiBlockChange {
        chunk_x: i32,
        chunk_z: i32,
        records: Vec<(u8, u8, u8, i32)>,
    },
    BlockChange {
        x: i32,
        y: i32,
        z: i32,
        block_state: i32,
    },
    MapChunkBulk {
        sky_light_sent: bool,
        columns: Vec<ChunkColumnData>,
    },
    SoundEffect {
        name: String,
        x: f64,
        y: f64,
        z: f64,
        volume: f32,
        pitch: f32,
    },
    SetSlot {
        window_id: i8,
        slot: i16,
        item: Option<SlotItem>,
    },
    WindowItems {
        window_id: u8,
        items: Vec<Option<SlotItem>>,
    },
    PlayerListItem(Vec<PlayerListAction>),
    ScoreboardObjective {
        name: String,
        mode: u8,
        value: String,
    },
    UpdateScore {
        item_name: String,
        action: u8,
        score_name: String,
        value: i32,
    },
    DisplayScoreboard {
        position: u8,
        score_name: String,
    },
    CustomPayload {
        channel: String,
        data: Vec<u8>,
    },
    Disconnect(String),
    SetCompression(i32),
    ResourcePackSend {
        url: String,
        hash: String,
    },
    Unknown(i32),
}

fn read_slot_item(r: &mut PacketReader<'_>) -> Result<Option<SlotItem>, String> {
    let item_id = r.read_i16()?;
    if item_id < 0 {
        return Ok(None);
    }
    let count = r.read_u8()?;
    let damage = r.read_i16()?;
    // Skip NBT tag if present (0x00 = TAG_End)
    if r.remaining() > 0 {
        let tag_type = r.read_u8()?;
        if tag_type != 0 {
            // Drain remaining slot NBT safely for basic inventory display
            let _ = r.read_remaining();
        }
    }
    Ok(Some(SlotItem {
        item_id,
        count,
        damage,
    }))
}

fn angle_byte_to_deg(b: i8) -> f32 {
    (b as f32) * 360.0 / 256.0
}

impl ClientboundPacket {
    pub fn decode_play(id: i32, payload: &[u8]) -> Result<Self, String> {
        let mut r = PacketReader::new(payload);
        Ok(match id {
            0x00 => Self::KeepAlive(r.read_varint()?),
            0x01 => {
                let entity_id = r.read_i32()?;
                let gamemode = r.read_u8()?;
                let dimension = r.read_i8()?;
                Self::JoinGame {
                    entity_id,
                    gamemode,
                    dimension,
                }
            }
            0x02 => Self::ChatMessage {
                json: r.read_string()?,
                position: r.read_u8()?,
            },
            0x06 => Self::UpdateHealth {
                health: r.read_f32()?,
                food: r.read_varint()?,
                saturation: r.read_f32()?,
            },
            0x08 => Self::PlayerPositionLook {
                x: r.read_f64()?,
                y: r.read_f64()?,
                z: r.read_f64()?,
                yaw: r.read_f32()?,
                pitch: r.read_f32()?,
                flags: r.read_u8()?,
            },
            0x09 => Self::HeldItemChange(r.read_i8()?),
            0x0C => {
                let entity_id = r.read_varint()?;
                let uuid = r.read_uuid()?;
                let x = r.read_i32()? as f64 / 32.0;
                let y = r.read_i32()? as f64 / 32.0;
                let z = r.read_i32()? as f64 / 32.0;
                let yaw = angle_byte_to_deg(r.read_i8()?);
                let pitch = angle_byte_to_deg(r.read_i8()?);
                Self::SpawnPlayer {
                    entity_id,
                    uuid,
                    x,
                    y,
                    z,
                    yaw,
                    pitch,
                }
            }
            0x12 => {
                let entity_id = r.read_varint()?;
                let vx = r.read_i16()? as f64 / 8000.0;
                let vy = r.read_i16()? as f64 / 8000.0;
                let vz = r.read_i16()? as f64 / 8000.0;
                Self::EntityVelocity {
                    entity_id,
                    vx,
                    vy,
                    vz,
                }
            }
            0x13 => {
                let count = r.read_varint()? as usize;
                let mut ids = Vec::with_capacity(count);
                for _ in 0..count {
                    ids.push(r.read_varint()?);
                }
                Self::DestroyEntities(ids)
            }
            0x15 => Self::EntityRelMove {
                entity_id: r.read_varint()?,
                dx: r.read_i8()? as f64 / 32.0,
                dy: r.read_i8()? as f64 / 32.0,
                dz: r.read_i8()? as f64 / 32.0,
            },
            0x16 => Self::EntityLook {
                entity_id: r.read_varint()?,
                yaw: angle_byte_to_deg(r.read_i8()?),
                pitch: angle_byte_to_deg(r.read_i8()?),
            },
            0x17 => Self::EntityLookAndRelMove {
                entity_id: r.read_varint()?,
                dx: r.read_i8()? as f64 / 32.0,
                dy: r.read_i8()? as f64 / 32.0,
                dz: r.read_i8()? as f64 / 32.0,
                yaw: angle_byte_to_deg(r.read_i8()?),
                pitch: angle_byte_to_deg(r.read_i8()?),
            },
            0x18 => Self::EntityTeleport {
                entity_id: r.read_varint()?,
                x: r.read_i32()? as f64 / 32.0,
                y: r.read_i32()? as f64 / 32.0,
                z: r.read_i32()? as f64 / 32.0,
                yaw: angle_byte_to_deg(r.read_i8()?),
                pitch: angle_byte_to_deg(r.read_i8()?),
            },
            0x1A => Self::EntityStatus {
                entity_id: r.read_i32()?,
                status: r.read_u8()?,
            },
            0x21 => Self::ChunkData(ChunkColumnData {
                chunk_x: r.read_i32()?,
                chunk_z: r.read_i32()?,
                continuous: r.read_bool()?,
                primary_bit_mask: r.read_u16()?,
                data: r.read_var_bytes()?,
            }),
            0x22 => {
                let chunk_x = r.read_i32()?;
                let chunk_z = r.read_i32()?;
                let count = r.read_varint()? as usize;
                let mut records = Vec::with_capacity(count);
                for _ in 0..count {
                    let xz = r.read_u8()?;
                    let y = r.read_u8()?;
                    let state = r.read_varint()?;
                    records.push(((xz >> 4) & 0xF, y, xz & 0xF, state));
                }
                Self::MultiBlockChange {
                    chunk_x,
                    chunk_z,
                    records,
                }
            }
            0x23 => {
                let (x, y, z) = r.read_position()?;
                let block_state = r.read_varint()?;
                Self::BlockChange {
                    x,
                    y,
                    z,
                    block_state,
                }
            }
            0x26 => {
                let sky_light_sent = r.read_bool()?;
                let count = r.read_varint()? as usize;
                let mut metas = Vec::with_capacity(count);
                for _ in 0..count {
                    metas.push((r.read_i32()?, r.read_i32()?, r.read_u16()?));
                }
                let mut columns = Vec::with_capacity(count);
                for (cx, cz, mask) in metas {
                    let sec_count = mask.count_ones() as usize;
                    let mut byte_len = sec_count * (8192 + 2048);
                    if sky_light_sent {
                        byte_len += sec_count * 2048;
                    }
                    byte_len += 256;
                    columns.push(ChunkColumnData {
                        chunk_x: cx,
                        chunk_z: cz,
                        continuous: true,
                        primary_bit_mask: mask,
                        data: r.read_bytes(byte_len)?,
                    });
                }
                Self::MapChunkBulk {
                    sky_light_sent,
                    columns,
                }
            }
            0x29 => Self::SoundEffect {
                name: r.read_string()?,
                x: r.read_i32()? as f64 / 8.0,
                y: r.read_i32()? as f64 / 8.0,
                z: r.read_i32()? as f64 / 8.0,
                volume: r.read_f32()?,
                pitch: r.read_u8()? as f32 / 63.0,
            },
            0x2F => {
                let window_id = r.read_i8()?;
                let slot = r.read_i16()?;
                let item = read_slot_item(&mut r).unwrap_or(None);
                Self::SetSlot {
                    window_id,
                    slot,
                    item,
                }
            }
            0x30 => {
                let window_id = r.read_u8()?;
                let count = r.read_i16()?.max(0) as usize;
                let mut items = Vec::with_capacity(count);
                for _ in 0..count {
                    items.push(read_slot_item(&mut r).unwrap_or(None));
                }
                Self::WindowItems { window_id, items }
            }
            0x38 => {
                let action = r.read_varint()?;
                let count = r.read_varint()? as usize;
                let mut actions = Vec::with_capacity(count);
                for _ in 0..count {
                    let uuid = r.read_uuid()?;
                    match action {
                        0 => {
                            let name = r.read_string()?;
                            let prop_count = r.read_varint()? as usize;
                            for _ in 0..prop_count {
                                let _ = r.read_string()?;
                                let _ = r.read_string()?;
                                if r.read_bool()? {
                                    let _ = r.read_string()?;
                                }
                            }
                            let gamemode = r.read_varint()?;
                            let ping = r.read_varint()?;
                            let display_name = if r.read_bool()? {
                                Some(r.read_string()?)
                            } else {
                                None
                            };
                            actions.push(PlayerListAction::Add {
                                uuid,
                                name,
                                gamemode,
                                ping,
                                display_name,
                            });
                        }
                        1 => actions.push(PlayerListAction::UpdateGamemode {
                            uuid,
                            gamemode: r.read_varint()?,
                        }),
                        2 => actions.push(PlayerListAction::UpdateLatency {
                            uuid,
                            ping: r.read_varint()?,
                        }),
                        3 => {
                            let display_name = if r.read_bool()? {
                                Some(r.read_string()?)
                            } else {
                                None
                            };
                            actions.push(PlayerListAction::UpdateDisplayName { uuid, display_name });
                        }
                        4 => actions.push(PlayerListAction::Remove { uuid }),
                        _ => break,
                    }
                }
                Self::PlayerListItem(actions)
            }
            0x3B => {
                let name = r.read_string()?;
                let mode = r.read_u8()?;
                let value = if mode == 0 || mode == 2 {
                    let v = r.read_string()?;
                    let _ = r.read_string()?; // type
                    v
                } else {
                    String::new()
                };
                Self::ScoreboardObjective { name, mode, value }
            }
            0x3C => {
                let item_name = r.read_string()?;
                let action = r.read_u8()?;
                let score_name = r.read_string()?;
                let value = if action != 1 { r.read_varint()? } else { 0 };
                Self::UpdateScore {
                    item_name,
                    action,
                    score_name,
                    value,
                }
            }
            0x3D => Self::DisplayScoreboard {
                position: r.read_u8()?,
                score_name: r.read_string()?,
            },
            0x3F => Self::CustomPayload {
                channel: r.read_string()?,
                data: r.read_remaining(),
            },
            0x40 => Self::Disconnect(r.read_string()?),
            0x46 => Self::SetCompression(r.read_varint()?),
            0x48 => Self::ResourcePackSend {
                url: r.read_string()?,
                hash: r.read_string()?,
            },
            _ => Self::Unknown(id),
        })
    }
}

pub fn encode_handshake(host: &str, port: u16, next_state: i32) -> (i32, Vec<u8>) {
    let mut w = PacketWriter::new();
    w.write_varint(PROTOCOL_VERSION_1_8_9);
    w.write_string(host);
    w.write_u16(port);
    w.write_varint(next_state);
    (0x00, w.buf)
}

pub fn encode_login_start(username: &str) -> (i32, Vec<u8>) {
    let mut w = PacketWriter::new();
    w.write_string(username);
    (0x00, w.buf)
}

pub fn encode_keep_alive(id: i32) -> (i32, Vec<u8>) {
    let mut w = PacketWriter::new();
    w.write_varint(id);
    (0x00, w.buf)
}

pub fn encode_chat_message(msg: &str) -> (i32, Vec<u8>) {
    let mut w = PacketWriter::new();
    w.write_string(msg);
    (0x01, w.buf)
}

pub fn encode_use_entity_attack(entity_id: i32) -> (i32, Vec<u8>) {
    let mut w = PacketWriter::new();
    w.write_varint(entity_id);
    w.write_varint(1); // attack
    (0x02, w.buf)
}

pub fn encode_player_pos_look(
    x: f64,
    y: f64,
    z: f64,
    yaw: f32,
    pitch: f32,
    on_ground: bool,
) -> (i32, Vec<u8>) {
    let mut w = PacketWriter::new();
    w.write_f64(x);
    w.write_f64(y);
    w.write_f64(z);
    w.write_f32(yaw);
    w.write_f32(pitch);
    w.write_bool(on_ground);
    (0x06, w.buf)
}

pub fn encode_player_digging(status: u8, x: i32, y: i32, z: i32, face: u8) -> (i32, Vec<u8>) {
    let mut w = PacketWriter::new();
    w.write_u8(status);
    w.write_position(x, y, z);
    w.write_u8(face);
    (0x07, w.buf)
}

pub fn encode_block_placement(x: i32, y: i32, z: i32, face: u8) -> (i32, Vec<u8>) {
    let mut w = PacketWriter::new();
    w.write_position(x, y, z);
    w.write_u8(face);
    w.write_i16(-1); // held item placeholder
    w.write_u8(8);
    w.write_u8(8);
    w.write_u8(8);
    (0x08, w.buf)
}

pub fn encode_held_item_change(slot: i16) -> (i32, Vec<u8>) {
    let mut w = PacketWriter::new();
    w.write_i16(slot);
    (0x09, w.buf)
}

pub fn encode_animation_swing() -> (i32, Vec<u8>) {
    (0x0A, Vec::new())
}

pub fn encode_entity_action(entity_id: i32, action_id: i32) -> (i32, Vec<u8>) {
    let mut w = PacketWriter::new();
    w.write_varint(entity_id);
    w.write_varint(action_id);
    w.write_varint(0);
    (0x0B, w.buf)
}

pub fn encode_client_settings() -> (i32, Vec<u8>) {
    let mut w = PacketWriter::new();
    w.write_string("en_US");
    w.write_u8(8);
    w.write_u8(0);
    w.write_bool(true);
    w.write_u8(0x7F);
    (0x15, w.buf)
}

pub fn encode_custom_payload(channel: &str, data: &[u8]) -> (i32, Vec<u8>) {
    let mut w = PacketWriter::new();
    w.write_string(channel);
    w.write_bytes(data);
    (0x17, w.buf)
}

pub fn encode_resource_pack_status(hash: &str, result: i32) -> (i32, Vec<u8>) {
    let mut w = PacketWriter::new();
    w.write_string(hash);
    w.write_varint(result);
    (0x19, w.buf)
}
