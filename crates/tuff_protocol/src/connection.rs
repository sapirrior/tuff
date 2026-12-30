use crate::codec::{PacketReader, PacketWriter};
use crate::crypto::{StreamCipher, encrypt_rsa_pkcs1_v15, minecraft_server_hash};
use crate::packets::{
    ClientboundPacket, encode_client_settings, encode_custom_payload, encode_handshake,
    encode_login_start,
};
use flate2::Compression;
use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::{Duration, Instant};

#[derive(Debug, Clone)]
pub struct ServerPingInfo {
    pub motd: String,
    pub online_players: i32,
    pub max_players: i32,
    pub protocol: i32,
    pub latency_ms: u64,
}

#[derive(Deserialize)]
struct StatusResponseJson {
    #[serde(default)]
    description: serde_json::Value,
    players: Option<StatusPlayers>,
    version: Option<StatusVersion>,
}

#[derive(Deserialize)]
struct StatusPlayers {
    max: i32,
    online: i32,
}

#[derive(Deserialize)]
struct StatusVersion {
    protocol: i32,
}

pub struct MinecraftConnection {
    stream: TcpStream,
    cipher: Option<StreamCipher>,
    compression_threshold: Option<i32>,
    read_buf: Vec<u8>,
}

impl MinecraftConnection {
    pub fn connect_tcp(host: &str, port: u16) -> Result<Self, String> {
        let addr = (host, port)
            .to_socket_addrs()
            .map_err(|e| format!("DNS resolution failed: {e}"))?
            .next()
            .ok_or_else(|| "No addresses resolved".to_string())?;
        let stream = TcpStream::connect_timeout(&addr, Duration::from_secs(5))
            .map_err(|e| format!("TCP connect failed: {e}"))?;
        let _ = stream.set_nodelay(true);
        let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
        Ok(Self {
            stream,
            cipher: None,
            compression_threshold: None,
            read_buf: Vec::with_capacity(65536),
        })
    }

    pub fn set_nonblocking(&self, nonblocking: bool) -> Result<(), String> {
        self.stream
            .set_nonblocking(nonblocking)
            .map_err(|e| e.to_string())
    }

    pub fn send_packet(&mut self, packet_id: i32, payload: &[u8]) -> Result<(), String> {
        let mut inner = PacketWriter::new();
        inner.write_varint(packet_id);
        inner.write_bytes(payload);

        let frame_body = if let Some(threshold) = self.compression_threshold {
            let mut comp_w = PacketWriter::new();
            if (inner.buf.len() as i32) >= threshold {
                comp_w.write_varint(inner.buf.len() as i32);
                let mut enc = ZlibEncoder::new(Vec::new(), Compression::default());
                enc.write_all(&inner.buf).map_err(|e| e.to_string())?;
                let compressed = enc.finish().map_err(|e| e.to_string())?;
                comp_w.write_bytes(&compressed);
            } else {
                comp_w.write_varint(0);
                comp_w.write_bytes(&inner.buf);
            }
            comp_w.buf
        } else {
            inner.buf
        };

        let mut framed = PacketWriter::new();
        framed.write_varint(frame_body.len() as i32);
        framed.write_bytes(&frame_body);

        if let Some(cipher) = &mut self.cipher {
            cipher.encrypt(&mut framed.buf);
        }
        self.stream
            .write_all(&framed.buf)
            .map_err(|e| e.to_string())
    }

    fn read_raw_into_buf(&mut self) -> Result<bool, String> {
        let mut tmp = [0u8; 8192];
        match self.stream.read(&mut tmp) {
            Ok(0) => Err("Connection closed by server".into()),
            Ok(n) => {
                if let Some(cipher) = &mut self.cipher {
                    cipher.decrypt(&mut tmp[..n]);
                }
                self.read_buf.extend_from_slice(&tmp[..n]);
                Ok(true)
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => Ok(false),
            Err(e) => Err(e.to_string()),
        }
    }

    pub fn try_read_raw_packet(&mut self) -> Result<Option<(i32, Vec<u8>)>, String> {
        loop {
            if let Some((packet_len, hdr_len)) = try_peek_varint(&self.read_buf) {
                let total = hdr_len + packet_len as usize;
                if self.read_buf.len() >= total {
                    let body: Vec<u8> = self.read_buf.drain(..total).skip(hdr_len).collect();
                    let decompressed = if self.compression_threshold.is_some() {
                        let mut r = PacketReader::new(&body);
                        let data_len = r.read_varint()?;
                        let rest = r.read_remaining();
                        if data_len == 0 {
                            rest
                        } else {
                            let mut dec = ZlibDecoder::new(&rest[..]);
                            let mut out = Vec::with_capacity(data_len as usize);
                            dec.read_to_end(&mut out).map_err(|e| e.to_string())?;
                            out
                        }
                    } else {
                        body
                    };

                    let mut pr = PacketReader::new(&decompressed);
                    let id = pr.read_varint()?;
                    return Ok(Some((id, pr.read_remaining())));
                }
            }

            if !self.read_raw_into_buf()? {
                return Ok(None);
            }
        }
    }

    pub fn read_raw_packet_blocking(&mut self) -> Result<(i32, Vec<u8>), String> {
        loop {
            if let Some(pkt) = self.try_read_raw_packet()? {
                return Ok(pkt);
            }
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    pub fn try_read_play_packet(&mut self) -> Result<Option<ClientboundPacket>, String> {
        let Some((id, payload)) = self.try_read_raw_packet()? else {
            return Ok(None);
        };
        let pkt = ClientboundPacket::decode_play(id, &payload)?;
        if let ClientboundPacket::SetCompression(t) = pkt {
            self.compression_threshold = if t >= 0 { Some(t) } else { None };
        }
        Ok(Some(pkt))
    }
}

fn try_peek_varint(buf: &[u8]) -> Option<(i32, usize)> {
    let mut num_read = 0;
    let mut result = 0i32;
    for &byte in buf.iter().take(5) {
        let value = (byte & 0x7F) as i32;
        result |= value << (7 * num_read);
        num_read += 1;
        if (byte & 0x80) == 0 {
            return Some((result, num_read));
        }
    }
    None
}

pub fn ping_server(host: &str, port: u16) -> Result<ServerPingInfo, String> {
    let mut conn = MinecraftConnection::connect_tcp(host, port)?;
    let (hid, hpayload) = encode_handshake(host, port, 1);
    conn.send_packet(hid, &hpayload)?;
    conn.send_packet(0x00, &[])?;

    let (rid, rpayload) = conn.read_raw_packet_blocking()?;
    if rid != 0x00 {
        return Err(format!("Unexpected status packet id {rid}"));
    }
    let mut pr = PacketReader::new(&rpayload);
    let json_str = pr.read_string()?;
    let parsed: StatusResponseJson =
        serde_json::from_str(&json_str).map_err(|e| format!("Invalid status JSON: {e}"))?;

    let start = Instant::now();
    let mut ping_w = PacketWriter::new();
    ping_w.write_i64(123456789);
    conn.send_packet(0x01, &ping_w.buf)?;
    let _ = conn.read_raw_packet_blocking()?;
    let latency_ms = start.elapsed().as_millis() as u64;

    let motd = extract_motd_text(&parsed.description);
    let (online_players, max_players) = parsed
        .players
        .map(|p| (p.online, p.max))
        .unwrap_or((0, 0));
    let protocol = parsed.version.map(|v| v.protocol).unwrap_or(0);

    Ok(ServerPingInfo {
        motd,
        online_players,
        max_players,
        protocol,
        latency_ms,
    })
}

fn extract_motd_text(val: &serde_json::Value) -> String {
    match val {
        serde_json::Value::String(s) => s.clone(),
        serde_json::Value::Object(map) => {
            let mut out = map
                .get("text")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            if let Some(serde_json::Value::Array(extra)) = map.get("extra") {
                for item in extra {
                    out.push_str(&extract_motd_text(item));
                }
            }
            out
        }
        _ => String::new(),
    }
}

#[derive(Serialize)]
struct MojangJoinRequest<'a> {
    #[serde(rename = "accessToken")]
    access_token: &'a str,
    #[serde(rename = "selectedProfile")]
    selected_profile: &'a str,
    #[serde(rename = "serverId")]
    server_id: &'a str,
}

/// Connects and completes 1.8.9 Login state, returning a Play-state `MinecraftConnection`.
pub fn login_to_server(
    host: &str,
    port: u16,
    username: &str,
    online_auth: Option<(&str, &str)>, // (uuid_no_dashes, mc_access_token)
) -> Result<MinecraftConnection, String> {
    let mut conn = MinecraftConnection::connect_tcp(host, port)?;
    let (hid, hpayload) = encode_handshake(host, port, 2);
    conn.send_packet(hid, &hpayload)?;
    let (lid, lpayload) = encode_login_start(username);
    conn.send_packet(lid, &lpayload)?;

    loop {
        let (id, payload) = conn.read_raw_packet_blocking()?;
        let mut r = PacketReader::new(&payload);
        match id {
            0x00 => {
                let reason = r.read_string()?;
                return Err(format!("Disconnected: {reason}"));
            }
            0x01 => {
                let server_id = r.read_string()?;
                let pub_key = r.read_var_bytes()?;
                let verify_token = r.read_var_bytes()?;

                let mut shared_secret = [0u8; 16];
                rand::thread_rng().fill_bytes(&mut shared_secret);

                if let Some((uuid, access_token)) = online_auth {
                    let server_hash = minecraft_server_hash(&server_id, &shared_secret, &pub_key);
                    let req = MojangJoinRequest {
                        access_token,
                        selected_profile: uuid,
                        server_id: &server_hash,
                    };
                    let resp = ureq::post("https://sessionserver.mojang.com/session/minecraft/join")
                        .header("Content-Type", "application/json")
                        .send(serde_json::to_string(&req).map_err(|e| e.to_string())?)
                        .map_err(|e| format!("Mojang session join failed: {e}"))?;
                    if resp.status().as_u16() >= 400 {
                        return Err(format!("Mojang session join HTTP {}", resp.status()));
                    }
                } else if !server_id.is_empty() {
                    // Online-mode server with offline account still needs encryption response,
                    // though the server will reject invalid session.
                }

                let enc_secret = encrypt_rsa_pkcs1_v15(&pub_key, &shared_secret)?;
                let enc_token = encrypt_rsa_pkcs1_v15(&pub_key, &verify_token)?;

                let mut w = PacketWriter::new();
                w.write_varint(enc_secret.len() as i32);
                w.write_bytes(&enc_secret);
                w.write_varint(enc_token.len() as i32);
                w.write_bytes(&enc_token);
                conn.send_packet(0x01, &w.buf)?;
                conn.cipher = Some(StreamCipher::new(&shared_secret));
            }
            0x02 => {
                // Login Success!
                let (cs_id, cs_payload) = encode_client_settings();
                conn.send_packet(cs_id, &cs_payload)?;
                let mut brand_w = PacketWriter::new();
                brand_w.write_string("vanilla");
                let (cp_id, cp_payload) = encode_custom_payload("MC|Brand", &brand_w.buf);
                conn.send_packet(cp_id, &cp_payload)?;
                conn.set_nonblocking(true)?;
                return Ok(conn);
            }
            0x03 => {
                let threshold = r.read_varint()?;
                conn.compression_threshold = if threshold >= 0 { Some(threshold) } else { None };
            }
            other => return Err(format!("Unexpected login packet 0x{other:02X}")),
        }
    }
}
