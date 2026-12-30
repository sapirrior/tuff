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
    PlayerPositionLook {
        x: f64,
        y: f64,
        z: f64,
        yaw: f32,
        pitch: f32,
        flags: u8,
    },
    ChunkData(ChunkColumnData),
    MapChunkBulk {
        sky_light_sent: bool,
        columns: Vec<ChunkColumnData>,
    },
    BlockChange {
        x: i32,
        y: i32,
        z: i32,
        block_state: i32,
    },
    MultiBlockChange {
        chunk_x: i32,
        chunk_z: i32,
        records: Vec<(u8, u8, u8, i32)>,
    },
    SetCompression(i32),
    CustomPayload {
        channel: String,
        data: Vec<u8>,
    },
    Disconnect(String),
    Unknown(i32),
}

impl ClientboundPacket {
    pub fn decode_play(id: i32, payload: &[u8]) -> Result<Self, String> {
        let mut r = PacketReader::new(payload);
        Ok(match id {
            0x00 => Self::KeepAlive(r.read_varint()?),
            0x01 => {
                let entity_id = r.read_i32()?;
                let gamemode = r.read_u8()?;
                let dimension = r.read_u8()? as i8;
                Self::JoinGame {
                    entity_id,
                    gamemode,
                    dimension,
                }
            }
            0x02 => {
                let json = r.read_string()?;
                let position = r.read_u8()?;
                Self::ChatMessage { json, position }
            }
            0x08 => {
                let x = r.read_f64()?;
                let y = r.read_f64()?;
                let z = r.read_f64()?;
                let yaw = r.read_f32()?;
                let pitch = r.read_f32()?;
                let flags = r.read_u8()?;
                Self::PlayerPositionLook {
                    x,
                    y,
                    z,
                    yaw,
                    pitch,
                    flags,
                }
            }
            0x21 => {
                let chunk_x = r.read_i32()?;
                let chunk_z = r.read_i32()?;
                let continuous = r.read_bool()?;
                let primary_bit_mask = r.read_u16()?;
                let data = r.read_var_bytes()?;
                Self::ChunkData(ChunkColumnData {
                    chunk_x,
                    chunk_z,
                    continuous,
                    primary_bit_mask,
                    data,
                })
            }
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
                    let cx = r.read_i32()?;
                    let cz = r.read_i32()?;
                    let mask = r.read_u16()?;
                    metas.push((cx, cz, mask));
                }
                let mut columns = Vec::with_capacity(count);
                for (cx, cz, mask) in metas {
                    let sec_count = mask.count_ones() as usize;
                    let mut byte_len = sec_count * (8192 + 2048);
                    if sky_light_sent {
                        byte_len += sec_count * 2048;
                    }
                    byte_len += 256; // biome array
                    let data = r.read_bytes(byte_len)?;
                    columns.push(ChunkColumnData {
                        chunk_x: cx,
                        chunk_z: cz,
                        continuous: true,
                        primary_bit_mask: mask,
                        data,
                    });
                }
                Self::MapChunkBulk {
                    sky_light_sent,
                    columns,
                }
            }
            0x3F => {
                let channel = r.read_string()?;
                let data = r.read_remaining();
                Self::CustomPayload { channel, data }
            }
            0x40 => Self::Disconnect(r.read_string()?),
            0x46 => Self::SetCompression(r.read_varint()?),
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
