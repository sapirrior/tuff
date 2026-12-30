use std::io::{Cursor, Read};

#[derive(Debug, Default, Clone)]
pub struct PacketWriter {
    pub buf: Vec<u8>,
}

impl PacketWriter {
    pub fn new() -> Self {
        Self { buf: Vec::new() }
    }

    pub fn write_u8(&mut self, v: u8) {
        self.buf.push(v);
    }

    pub fn write_bool(&mut self, v: bool) {
        self.buf.push(u8::from(v));
    }

    pub fn write_u16(&mut self, v: u16) {
        self.buf.extend_from_slice(&v.to_be_bytes());
    }

    pub fn write_i16(&mut self, v: i16) {
        self.buf.extend_from_slice(&v.to_be_bytes());
    }

    pub fn write_i32(&mut self, v: i32) {
        self.buf.extend_from_slice(&v.to_be_bytes());
    }

    pub fn write_i64(&mut self, v: i64) {
        self.buf.extend_from_slice(&v.to_be_bytes());
    }

    pub fn write_f32(&mut self, v: f32) {
        self.buf.extend_from_slice(&v.to_be_bytes());
    }

    pub fn write_f64(&mut self, v: f64) {
        self.buf.extend_from_slice(&v.to_be_bytes());
    }

    pub fn write_varint(&mut self, mut value: i32) {
        loop {
            let mut temp = (value & 0x7F) as u8;
            value = ((value as u32) >> 7) as i32;
            if value != 0 {
                temp |= 0x80;
            }
            self.buf.push(temp);
            if value == 0 {
                break;
            }
        }
    }

    pub fn write_string(&mut self, s: &str) {
        self.write_varint(s.len() as i32);
        self.buf.extend_from_slice(s.as_bytes());
    }

    pub fn write_position(&mut self, x: i32, y: i32, z: i32) {
        let val = (((x as i64) & 0x3FFFFFF) << 38)
            | (((y as i64) & 0xFFF) << 26)
            | ((z as i64) & 0x3FFFFFF);
        self.write_i64(val);
    }

    pub fn write_bytes(&mut self, bytes: &[u8]) {
        self.buf.extend_from_slice(bytes);
    }
}

pub struct PacketReader<'a> {
    cursor: Cursor<&'a [u8]>,
}

impl<'a> PacketReader<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Self {
            cursor: Cursor::new(data),
        }
    }

    pub fn remaining(&self) -> usize {
        self.cursor.get_ref().len() - self.cursor.position() as usize
    }

    pub fn read_u8(&mut self) -> Result<u8, String> {
        let mut b = [0u8; 1];
        self.cursor.read_exact(&mut b).map_err(|e| e.to_string())?;
        Ok(b[0])
    }

    pub fn read_i8(&mut self) -> Result<i8, String> {
        Ok(self.read_u8()? as i8)
    }

    pub fn read_bool(&mut self) -> Result<bool, String> {
        Ok(self.read_u8()? != 0)
    }

    pub fn read_i16(&mut self) -> Result<i16, String> {
        let mut b = [0u8; 2];
        self.cursor.read_exact(&mut b).map_err(|e| e.to_string())?;
        Ok(i16::from_be_bytes(b))
    }

    pub fn read_u16(&mut self) -> Result<u16, String> {
        let mut b = [0u8; 2];
        self.cursor.read_exact(&mut b).map_err(|e| e.to_string())?;
        Ok(u16::from_be_bytes(b))
    }

    pub fn read_i32(&mut self) -> Result<i32, String> {
        let mut b = [0u8; 4];
        self.cursor.read_exact(&mut b).map_err(|e| e.to_string())?;
        Ok(i32::from_be_bytes(b))
    }

    pub fn read_f32(&mut self) -> Result<f32, String> {
        let mut b = [0u8; 4];
        self.cursor.read_exact(&mut b).map_err(|e| e.to_string())?;
        Ok(f32::from_be_bytes(b))
    }

    pub fn read_f64(&mut self) -> Result<f64, String> {
        let mut b = [0u8; 8];
        self.cursor.read_exact(&mut b).map_err(|e| e.to_string())?;
        Ok(f64::from_be_bytes(b))
    }

    pub fn read_varint(&mut self) -> Result<i32, String> {
        let mut num_read = 0;
        let mut result = 0i32;
        loop {
            let read = self.read_u8()?;
            let value = (read & 0x7F) as i32;
            result |= value << (7 * num_read);
            num_read += 1;
            if num_read > 5 {
                return Err("VarInt too big".into());
            }
            if (read & 0x80) == 0 {
                break;
            }
        }
        Ok(result)
    }

    pub fn read_bytes(&mut self, len: usize) -> Result<Vec<u8>, String> {
        let mut out = vec![0u8; len];
        self.cursor.read_exact(&mut out).map_err(|e| e.to_string())?;
        Ok(out)
    }

    pub fn read_var_bytes(&mut self) -> Result<Vec<u8>, String> {
        let len = self.read_varint()? as usize;
        self.read_bytes(len)
    }

    pub fn read_string(&mut self) -> Result<String, String> {
        let bytes = self.read_var_bytes()?;
        String::from_utf8(bytes).map_err(|e| e.to_string())
    }

    pub fn read_position(&mut self) -> Result<(i32, i32, i32), String> {
        let mut b = [0u8; 8];
        self.cursor.read_exact(&mut b).map_err(|e| e.to_string())?;
        let val = i64::from_be_bytes(b);
        let x = (val >> 38) as i32;
        let y = ((val >> 26) & 0xFFF) as i32;
        let z = (val << 38 >> 38) as i32;
        let y = if y >= 2048 { y - 4096 } else { y };
        Ok((x, y, z))
    }

    pub fn read_uuid(&mut self) -> Result<[u8; 16], String> {
        let mut b = [0u8; 16];
        self.cursor.read_exact(&mut b).map_err(|e| e.to_string())?;
        Ok(b)
    }

    pub fn read_remaining(&mut self) -> Vec<u8> {
        let pos = self.cursor.position() as usize;
        self.cursor.get_ref()[pos..].to_vec()
    }
}
