//! Port of `@angular/compiler/src/i18n/digest.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/i18n/digest.ts`

use crate::i18n::i18n_ast::{
    BlockPlaceholder, Container, Icu, IcuPlaceholder, Message, Node, Placeholder, TagPlaceholder,
    Text, Visitor,
};
use crate::util::Byte;

/// Return the message id or compute it using the XLIFF1 digest.
pub fn digest(message: &Message) -> String {
    if !message.id.is_empty() {
        message.id.clone()
    } else {
        compute_digest(message)
    }
}

/// Compute the message id using the XLIFF1 digest (SHA-1).
pub fn compute_digest(message: &Message) -> String {
    let serialized = serialize_nodes(&message.nodes).join("");
    sha1(&format!("{serialized}[{}]", message.meaning))
}

/// Return the message id or compute it using the XLIFF2/XMB/`$localize` digest.
pub fn decimal_digest(message: &Message) -> String {
    if !message.id.is_empty() {
        message.id.clone()
    } else {
        compute_decimal_digest(message)
    }
}

/// Compute the message id using the XLIFF2/XMB/`$localize` digest.
pub fn compute_decimal_digest(message: &Message) -> String {
    let mut visitor = SerializerVisitor {
        ignore_icu_exp: true,
    };
    let parts: Vec<String> = message
        .nodes
        .iter()
        .map(|n| n.visit(&mut visitor, ()))
        .collect();
    compute_msg_id(&parts.join(""), &message.meaning)
}

/// Serialize the i18n AST to an XML-like string list in order to generate a UID.
///
/// Also used in i18n parser and serializer tests.
pub fn serialize_nodes(nodes: &[Node]) -> Vec<String> {
    let mut visitor = SerializerVisitor {
        ignore_icu_exp: false,
    };
    nodes.iter().map(|n| n.visit(&mut visitor, ())).collect()
}

struct SerializerVisitor {
    ignore_icu_exp: bool,
}

impl Visitor<()> for SerializerVisitor {
    type Result = String;

    fn visit_text(&mut self, text: &Text, _context: ()) -> String {
        text.value.clone()
    }

    fn visit_container(&mut self, container: &Container, _context: ()) -> String {
        let inner: Vec<String> = container
            .children
            .iter()
            .map(|child| child.visit(self, ()))
            .collect();
        format!("[{}]", inner.join(", "))
    }

    fn visit_icu(&mut self, icu: &Icu, _context: ()) -> String {
        let str_cases: Vec<String> = icu
            .cases
            .iter()
            .map(|(k, v)| format!("{k} {{{}}}", v.visit(self, ())))
            .collect();
        if self.ignore_icu_exp {
            // Do not take the expression into account so message IDs stay identical if only the
            // expression changes.
            format!("{{{}, {}}}", icu.r#type, str_cases.join(", "))
        } else {
            format!(
                "{{{}, {}, {}}}",
                icu.expression,
                icu.r#type,
                str_cases.join(", ")
            )
        }
    }

    fn visit_tag_placeholder(&mut self, ph: &TagPlaceholder, _context: ()) -> String {
        if ph.is_void {
            format!("<ph tag name=\"{}\"/>", ph.start_name)
        } else {
            let children: Vec<String> = ph
                .children
                .iter()
                .map(|child| child.visit(self, ()))
                .collect();
            format!(
                "<ph tag name=\"{}\">{}</ph name=\"{}\">",
                ph.start_name,
                children.join(", "),
                ph.close_name
            )
        }
    }

    fn visit_placeholder(&mut self, ph: &Placeholder, _context: ()) -> String {
        if !ph.value.is_empty() {
            format!("<ph name=\"{}\">{}</ph>", ph.name, ph.value)
        } else {
            format!("<ph name=\"{}\"/>", ph.name)
        }
    }

    fn visit_icu_placeholder(&mut self, ph: &IcuPlaceholder, _context: ()) -> String {
        let icu_str = self.visit_icu(&ph.value, ());
        format!("<ph icu name=\"{}\">{icu_str}</ph>", ph.name)
    }

    fn visit_block_placeholder(&mut self, ph: &BlockPlaceholder, _context: ()) -> String {
        let children: Vec<String> = ph
            .children
            .iter()
            .map(|child| child.visit(self, ()))
            .collect();
        format!(
            "<ph block name=\"{}\">{}</ph name=\"{}\">",
            ph.start_name,
            children.join(", "),
            ph.close_name
        )
    }
}

/// Compute the SHA-1 of the given string (FIPS 180-4).
///
/// WARNING: This function has not been designed nor tested with security in mind.
/// DO NOT USE IT IN A SECURITY SENSITIVE CONTEXT.
#[allow(clippy::many_single_char_names)]
pub fn sha1(s: &str) -> String {
    let utf8: &[Byte] = s.as_bytes();
    let mut words32 = bytes_to_words32(utf8, Endian::Big);
    let bit_len = utf8.len() * 8;

    let last_idx = (((bit_len + 64) >> 9) << 4) + 15;
    if words32.len() <= last_idx {
        words32.resize(last_idx + 1, 0);
    }

    words32[bit_len >> 5] |= 0x80u32 << (24 - (bit_len % 32));
    words32[last_idx - 1] = (bit_len as u64 >> 32) as u32;
    words32[last_idx] = bit_len as u32;

    let mut w = [0u32; 80];
    let mut a: u32 = 0x6745_2301;
    let mut b: u32 = 0xefcd_ab89;
    let mut c: u32 = 0x98ba_dcfe;
    let mut d: u32 = 0x1032_5476;
    let mut e: u32 = 0xc3d2_e1f0;

    let mut i = 0;
    while i < words32.len() {
        let h0 = a;
        let h1 = b;
        let h2 = c;
        let h3 = d;
        let h4 = e;

        for j in 0..80 {
            if j < 16 {
                w[j] = words32[i + j];
            } else {
                w[j] = (w[j - 3] ^ w[j - 8] ^ w[j - 14] ^ w[j - 16]).rotate_left(1);
            }

            let (f, k) = fk(j, b, c, d);
            let temp = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(w[j]);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = temp;
        }

        a = a.wrapping_add(h0);
        b = b.wrapping_add(h1);
        c = c.wrapping_add(h2);
        d = d.wrapping_add(h3);
        e = e.wrapping_add(h4);

        i += 16;
    }

    format!("{a:08x}{b:08x}{c:08x}{d:08x}{e:08x}")
}

fn fk(index: usize, b: u32, c: u32, d: u32) -> (u32, u32) {
    if index < 20 {
        ((b & c) | (!b & d), 0x5a82_7999)
    } else if index < 40 {
        (b ^ c ^ d, 0x6ed9_eba1)
    } else if index < 60 {
        ((b & c) | (b & d) | (c & d), 0x8f1b_bcdc)
    } else {
        (b ^ c ^ d, 0xca62_c1d6)
    }
}

/// Compute the 64-bit fingerprint of the given string.
///
/// Based on Closure Compiler's `GoogleJsMessageIdGenerator.java`.
pub fn fingerprint(s: &str) -> u64 {
    let utf8 = s.as_bytes();

    let mut hi = hash32(utf8, 0);
    let mut lo = hash32(utf8, 102_072);

    if hi == 0 && (lo == 0 || lo == 1) {
        hi ^= 0x130f_9bef;
        // `-0x6b5f56d8` as two's-complement 32-bit unsigned integer (`0x94a0a928`)
        lo ^= (-0x6b5f_56d8i32) as u32;
    }

    ((hi as u64) << 32) | (lo as u64)
}

/// Compute the decimal message ID for `$localize`, XLIFF 2.0, and XMB/XTB.
pub fn compute_msg_id(msg: &str, meaning: &str) -> String {
    let mut msg_fingerprint = fingerprint(msg);

    if !meaning.is_empty() {
        // Rotate the 64-bit message fingerprint one bit to the left and then add the meaning
        // fingerprint.
        msg_fingerprint = msg_fingerprint
            .rotate_left(1)
            .wrapping_add(fingerprint(meaning));
    }

    (msg_fingerprint & 0x7fff_ffff_ffff_ffff).to_string()
}

fn read_u32_le(bytes: &[u8], index: usize) -> u32 {
    u32::from_le_bytes([
        bytes[index],
        bytes[index + 1],
        bytes[index + 2],
        bytes[index + 3],
    ])
}

fn hash32(bytes: &[u8], mut c: u32) -> u32 {
    let length = bytes.len();
    let mut a: u32 = 0x9e37_79b9;
    let mut b: u32 = 0x9e37_79b9;
    let mut index = 0usize;

    while index + 12 <= length {
        a = a.wrapping_add(read_u32_le(bytes, index));
        b = b.wrapping_add(read_u32_le(bytes, index + 4));
        c = c.wrapping_add(read_u32_le(bytes, index + 8));
        (a, b, c) = mix(a, b, c);
        index += 12;
    }

    let remainder = length - index;

    // The first byte of c is reserved for the length.
    c = c.wrapping_add(length as u32);

    if remainder >= 4 {
        a = a.wrapping_add(read_u32_le(bytes, index));
        index += 4;

        if remainder >= 8 {
            b = b.wrapping_add(read_u32_le(bytes, index));
            index += 4;

            // Partial 32-bit word for c
            if remainder >= 9 {
                c = c.wrapping_add((bytes[index] as u32) << 8);
                index += 1;
            }
            if remainder >= 10 {
                c = c.wrapping_add((bytes[index] as u32) << 16);
                index += 1;
            }
            if remainder == 11 {
                c = c.wrapping_add((bytes[index] as u32) << 24);
            }
        } else {
            // Partial 32-bit word for b
            if remainder >= 5 {
                b = b.wrapping_add(bytes[index] as u32);
                index += 1;
            }
            if remainder >= 6 {
                b = b.wrapping_add((bytes[index] as u32) << 8);
                index += 1;
            }
            if remainder == 7 {
                b = b.wrapping_add((bytes[index] as u32) << 16);
            }
        }
    } else {
        // Partial 32-bit word for a
        if remainder >= 1 {
            a = a.wrapping_add(bytes[index] as u32);
            index += 1;
        }
        if remainder >= 2 {
            a = a.wrapping_add((bytes[index] as u32) << 8);
            index += 1;
        }
        if remainder == 3 {
            a = a.wrapping_add((bytes[index] as u32) << 16);
        }
    }

    mix(a, b, c).2
}

fn mix(mut a: u32, mut b: u32, mut c: u32) -> (u32, u32, u32) {
    a = a.wrapping_sub(b);
    a = a.wrapping_sub(c);
    a ^= c >> 13;
    b = b.wrapping_sub(c);
    b = b.wrapping_sub(a);
    b ^= a << 8;
    c = c.wrapping_sub(a);
    c = c.wrapping_sub(b);
    c ^= b >> 13;
    a = a.wrapping_sub(b);
    a = a.wrapping_sub(c);
    a ^= c >> 12;
    b = b.wrapping_sub(c);
    b = b.wrapping_sub(a);
    b ^= a << 16;
    c = c.wrapping_sub(a);
    c = c.wrapping_sub(b);
    c ^= b >> 5;
    a = a.wrapping_sub(b);
    a = a.wrapping_sub(c);
    a ^= c >> 3;
    b = b.wrapping_sub(c);
    b = b.wrapping_sub(a);
    b ^= a << 10;
    c = c.wrapping_sub(a);
    c = c.wrapping_sub(b);
    c ^= b >> 15;
    (a, b, c)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Endian {
    #[allow(dead_code)]
    Little,
    Big,
}

fn bytes_to_words32(bytes: &[Byte], endian: Endian) -> Vec<u32> {
    let size = (bytes.len() + 3) >> 2;
    let mut words32 = Vec::with_capacity(size);
    for i in 0..size {
        words32.push(word_at(bytes, i * 4, endian));
    }
    words32
}

fn byte_at(bytes: &[Byte], index: usize) -> u32 {
    bytes.get(index).copied().unwrap_or(0) as u32
}

fn word_at(bytes: &[Byte], index: usize, endian: Endian) -> u32 {
    let mut word = 0u32;
    if endian == Endian::Big {
        for i in 0..4 {
            word = word.wrapping_add(byte_at(bytes, index + i) << (24 - 8 * i));
        }
    } else {
        for i in 0..4 {
            word = word.wrapping_add(byte_at(bytes, index + i) << (8 * i));
        }
    }
    word
}
