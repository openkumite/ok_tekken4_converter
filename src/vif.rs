//! VIF (PS2 vector interface) command stream walker. Only decodes what the
//! character/stage mesh streams use: STCYCL, UNPACK and the no-payload codes.
#[derive(Debug, Clone)]
pub enum Op {
    Unpack { kind: u8, num: usize, addr: u16, data: usize },
    Mscal,
    Flushe,
    Other,
}

pub fn walk(d: &[u8], mut o: usize, end: usize) -> Vec<Op> {
    let end = end.min(d.len());
    let mut out = Vec::new();
    while o + 4 <= end {
        let c = u32::from_le_bytes(d[o..o + 4].try_into().unwrap());
        let cmd = ((c >> 24) & 0x7f) as u8;
        let num = ((c >> 16) & 0xff) as usize;
        let imm = (c & 0xffff) as u16;
        match cmd {
            0x00..=0x07 | 0x11 | 0x13 => { out.push(Op::Other); o += 4; }
            0x10 => { out.push(Op::Flushe); o += 4; }
            0x14 | 0x15 | 0x17 => { out.push(Op::Mscal); o += 4; }
            0x20 => { out.push(Op::Other); o += 8; }
            0x30 | 0x31 => { out.push(Op::Other); o += 20; }
            0x50 | 0x51 => { let q = if imm == 0 { 65536 } else { imm as usize }; out.push(Op::Other); o += 4 + q * 16; }
            0x60..=0x7f => {
                let n = if num == 0 { 256 } else { num };
                let vn = ((cmd >> 2) & 3) as usize + 1;
                let vl = cmd & 3;
                let bytes = if vl == 3 { n * 2 } else { n * vn * [4, 2, 1][vl as usize] };
                out.push(Op::Unpack { kind: cmd & 0x6f, num: n, addr: imm & 0x3ff, data: o + 4 });
                o += 4 + ((bytes + 3) & !3);
            }
            _ => break,
        }
    }
    out
}
