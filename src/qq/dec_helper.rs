pub const ENCRYPT: i32 = 1;
pub const DECRYPT: i32 = 0;

#[inline]
fn bitnum(a: &[u8], b: usize, c: u32) -> u32 {
    let idx = (b / 32) * 4 + 3 - (b % 32) / 8;
    (((a[idx] as u32) >> (7 - (b % 8))) & 0x01) << c
}

#[inline]
fn bitnum_int_r(a: u32, b: u32, c: u32) -> u32 {
    ((a >> (31 - b)) & 0x0000_0001) << c
}

#[inline]
fn bitnum_int_l(a: u32, b: u32, c: u32) -> u32 {
    ((((a as u64) << b) & 0x8000_0000) >> c) as u32
}

#[inline]
fn sboxbit(a: u8) -> usize {
    ((a & 0x20) | ((a & 0x1f) >> 1) | ((a & 0x01) << 4)) as usize
}

const SBOX1: [u8; 64] = [
    14, 4, 13, 1, 2, 15, 11, 8, 3, 10, 6, 12, 5, 9, 0, 7, 0, 15, 7, 4, 14, 2, 13, 1, 10, 6, 12, 11,
    9, 5, 3, 8, 4, 1, 14, 8, 13, 6, 2, 11, 15, 12, 9, 7, 3, 10, 5, 0, 15, 12, 8, 2, 4, 9, 1, 7, 5,
    11, 3, 14, 10, 0, 6, 13,
];

// 注意：第 2 行第 8 列保留原代码中的 15（非标准 DES 中的 14）
const SBOX2: [u8; 64] = [
    15, 1, 8, 14, 6, 11, 3, 4, 9, 7, 2, 13, 12, 0, 5, 10, 3, 13, 4, 7, 15, 2, 8, 15, 12, 0, 1, 10,
    6, 9, 11, 5, 0, 14, 7, 11, 10, 4, 13, 1, 5, 8, 12, 6, 9, 3, 2, 15, 13, 8, 10, 1, 3, 15, 4, 2,
    11, 6, 7, 12, 0, 5, 14, 9,
];

const SBOX3: [u8; 64] = [
    10, 0, 9, 14, 6, 3, 15, 5, 1, 13, 12, 7, 11, 4, 2, 8, 13, 7, 0, 9, 3, 4, 6, 10, 2, 8, 5, 14,
    12, 11, 15, 1, 13, 6, 4, 9, 8, 15, 3, 0, 11, 1, 2, 12, 5, 10, 14, 7, 1, 10, 13, 0, 6, 9, 8, 7,
    4, 15, 14, 3, 11, 5, 2, 12,
];

// 注意：第 4 行第 6 列保留原代码中的 10（非标准 DES 中的 1）
const SBOX4: [u8; 64] = [
    7, 13, 14, 3, 0, 6, 9, 10, 1, 2, 8, 5, 11, 12, 4, 15, 13, 8, 11, 5, 6, 15, 0, 3, 4, 7, 2, 12,
    1, 10, 14, 9, 10, 6, 9, 0, 12, 11, 7, 13, 15, 1, 3, 14, 5, 2, 8, 4, 3, 15, 0, 6, 10, 10, 13, 8,
    9, 4, 5, 11, 12, 7, 2, 14,
];

const SBOX5: [u8; 64] = [
    2, 12, 4, 1, 7, 10, 11, 6, 8, 5, 3, 15, 13, 0, 14, 9, 14, 11, 2, 12, 4, 7, 13, 1, 5, 0, 15, 10,
    3, 9, 8, 6, 4, 2, 1, 11, 10, 13, 7, 8, 15, 9, 12, 5, 6, 3, 0, 14, 11, 8, 12, 7, 1, 14, 2, 13,
    6, 15, 0, 9, 10, 4, 5, 3,
];

const SBOX6: [u8; 64] = [
    12, 1, 10, 15, 9, 2, 6, 8, 0, 13, 3, 4, 14, 7, 5, 11, 10, 15, 4, 2, 7, 12, 9, 5, 6, 1, 13, 14,
    0, 11, 3, 8, 9, 14, 15, 5, 2, 8, 12, 3, 7, 0, 4, 10, 1, 13, 11, 6, 4, 3, 2, 12, 9, 5, 15, 10,
    11, 14, 1, 7, 6, 0, 8, 13,
];

const SBOX7: [u8; 64] = [
    4, 11, 2, 14, 15, 0, 8, 13, 3, 12, 9, 7, 5, 10, 6, 1, 13, 0, 11, 7, 4, 9, 1, 10, 14, 3, 5, 12,
    2, 15, 8, 6, 1, 4, 11, 13, 12, 3, 7, 14, 10, 15, 6, 8, 0, 5, 9, 2, 6, 11, 13, 8, 1, 4, 10, 7,
    9, 5, 0, 15, 14, 2, 3, 12,
];

const SBOX8: [u8; 64] = [
    13, 2, 8, 4, 6, 15, 11, 1, 10, 9, 3, 14, 5, 0, 12, 7, 1, 15, 13, 8, 10, 3, 7, 4, 12, 5, 6, 11,
    0, 14, 9, 2, 7, 11, 4, 1, 9, 12, 14, 2, 0, 6, 10, 13, 15, 3, 5, 8, 2, 1, 14, 7, 4, 10, 8, 13,
    15, 12, 9, 0, 3, 5, 6, 11,
];

pub fn key_schedule(key: &[u8], schedule: &mut [[u8; 6]; 16], mode: i32) {
    const KEY_RND_SHIFT: [u32; 16] = [1, 1, 2, 2, 2, 2, 2, 2, 1, 2, 2, 2, 2, 2, 2, 1];
    const KEY_PERM_C: [usize; 28] = [
        56, 48, 40, 32, 24, 16, 8, 0, 57, 49, 41, 33, 25, 17, 9, 1, 58, 50, 42, 34, 26, 18, 10, 2,
        59, 51, 43, 35,
    ];
    const KEY_PERM_D: [usize; 28] = [
        62, 54, 46, 38, 30, 22, 14, 6, 61, 53, 45, 37, 29, 21, 13, 5, 60, 52, 44, 36, 28, 20, 12,
        4, 27, 19, 11, 3,
    ];
    const KEY_COMPRESSION: [u32; 48] = [
        13, 16, 10, 23, 0, 4, 2, 27, 14, 5, 20, 9, 22, 18, 11, 3, 25, 7, 15, 6, 26, 19, 12, 1, 40,
        51, 30, 36, 46, 54, 29, 39, 50, 44, 32, 47, 43, 48, 38, 55, 33, 52, 45, 41, 49, 35, 28, 31,
    ];

    let mut c: u32 = 0;
    for (i, &perm) in KEY_PERM_C.iter().enumerate() {
        c |= bitnum(key, perm, 31 - i as u32);
    }

    let mut d: u32 = 0;
    for (i, &perm) in KEY_PERM_D.iter().enumerate() {
        d |= bitnum(key, perm, 31 - i as u32);
    }

    for (i, &shift) in KEY_RND_SHIFT.iter().enumerate() {
        c = ((c << shift) | (c >> (28 - shift))) & 0xFFFF_FFF0;
        d = ((d << shift) | (d >> (28 - shift))) & 0xFFFF_FFF0;

        let to_gen = if mode == DECRYPT { 15 - i } else { i };
        schedule[to_gen] = [0u8; 6];

        for j in 0..24 {
            schedule[to_gen][j / 8] |=
                bitnum_int_r(c, KEY_COMPRESSION[j], 7 - (j % 8) as u32) as u8;
        }
        // 保留原代码中的 `- 27`
        for j in 24..48 {
            schedule[to_gen][j / 8] |=
                bitnum_int_r(d, KEY_COMPRESSION[j] - 27, 7 - (j % 8) as u32) as u8;
        }
    }
}

fn ip(state: &mut [u32; 2], input: &[u8; 8]) {
    state[0] = bitnum(input, 57, 31)
        | bitnum(input, 49, 30)
        | bitnum(input, 41, 29)
        | bitnum(input, 33, 28)
        | bitnum(input, 25, 27)
        | bitnum(input, 17, 26)
        | bitnum(input, 9, 25)
        | bitnum(input, 1, 24)
        | bitnum(input, 59, 23)
        | bitnum(input, 51, 22)
        | bitnum(input, 43, 21)
        | bitnum(input, 35, 20)
        | bitnum(input, 27, 19)
        | bitnum(input, 19, 18)
        | bitnum(input, 11, 17)
        | bitnum(input, 3, 16)
        | bitnum(input, 61, 15)
        | bitnum(input, 53, 14)
        | bitnum(input, 45, 13)
        | bitnum(input, 37, 12)
        | bitnum(input, 29, 11)
        | bitnum(input, 21, 10)
        | bitnum(input, 13, 9)
        | bitnum(input, 5, 8)
        | bitnum(input, 63, 7)
        | bitnum(input, 55, 6)
        | bitnum(input, 47, 5)
        | bitnum(input, 39, 4)
        | bitnum(input, 31, 3)
        | bitnum(input, 23, 2)
        | bitnum(input, 15, 1)
        | bitnum(input, 7, 0);

    state[1] = bitnum(input, 56, 31)
        | bitnum(input, 48, 30)
        | bitnum(input, 40, 29)
        | bitnum(input, 32, 28)
        | bitnum(input, 24, 27)
        | bitnum(input, 16, 26)
        | bitnum(input, 8, 25)
        | bitnum(input, 0, 24)
        | bitnum(input, 58, 23)
        | bitnum(input, 50, 22)
        | bitnum(input, 42, 21)
        | bitnum(input, 34, 20)
        | bitnum(input, 26, 19)
        | bitnum(input, 18, 18)
        | bitnum(input, 10, 17)
        | bitnum(input, 2, 16)
        | bitnum(input, 60, 15)
        | bitnum(input, 52, 14)
        | bitnum(input, 44, 13)
        | bitnum(input, 36, 12)
        | bitnum(input, 28, 11)
        | bitnum(input, 20, 10)
        | bitnum(input, 12, 9)
        | bitnum(input, 4, 8)
        | bitnum(input, 62, 7)
        | bitnum(input, 54, 6)
        | bitnum(input, 46, 5)
        | bitnum(input, 38, 4)
        | bitnum(input, 30, 3)
        | bitnum(input, 22, 2)
        | bitnum(input, 14, 1)
        | bitnum(input, 6, 0);
}

fn inv_ip(state: &[u32; 2], output: &mut [u8; 8]) {
    output[3] = (bitnum_int_r(state[1], 7, 7)
        | bitnum_int_r(state[0], 7, 6)
        | bitnum_int_r(state[1], 15, 5)
        | bitnum_int_r(state[0], 15, 4)
        | bitnum_int_r(state[1], 23, 3)
        | bitnum_int_r(state[0], 23, 2)
        | bitnum_int_r(state[1], 31, 1)
        | bitnum_int_r(state[0], 31, 0)) as u8;

    output[2] = (bitnum_int_r(state[1], 6, 7)
        | bitnum_int_r(state[0], 6, 6)
        | bitnum_int_r(state[1], 14, 5)
        | bitnum_int_r(state[0], 14, 4)
        | bitnum_int_r(state[1], 22, 3)
        | bitnum_int_r(state[0], 22, 2)
        | bitnum_int_r(state[1], 30, 1)
        | bitnum_int_r(state[0], 30, 0)) as u8;

    output[1] = (bitnum_int_r(state[1], 5, 7)
        | bitnum_int_r(state[0], 5, 6)
        | bitnum_int_r(state[1], 13, 5)
        | bitnum_int_r(state[0], 13, 4)
        | bitnum_int_r(state[1], 21, 3)
        | bitnum_int_r(state[0], 21, 2)
        | bitnum_int_r(state[1], 29, 1)
        | bitnum_int_r(state[0], 29, 0)) as u8;

    output[0] = (bitnum_int_r(state[1], 4, 7)
        | bitnum_int_r(state[0], 4, 6)
        | bitnum_int_r(state[1], 12, 5)
        | bitnum_int_r(state[0], 12, 4)
        | bitnum_int_r(state[1], 20, 3)
        | bitnum_int_r(state[0], 20, 2)
        | bitnum_int_r(state[1], 28, 1)
        | bitnum_int_r(state[0], 28, 0)) as u8;

    output[7] = (bitnum_int_r(state[1], 3, 7)
        | bitnum_int_r(state[0], 3, 6)
        | bitnum_int_r(state[1], 11, 5)
        | bitnum_int_r(state[0], 11, 4)
        | bitnum_int_r(state[1], 19, 3)
        | bitnum_int_r(state[0], 19, 2)
        | bitnum_int_r(state[1], 27, 1)
        | bitnum_int_r(state[0], 27, 0)) as u8;

    output[6] = (bitnum_int_r(state[1], 2, 7)
        | bitnum_int_r(state[0], 2, 6)
        | bitnum_int_r(state[1], 10, 5)
        | bitnum_int_r(state[0], 10, 4)
        | bitnum_int_r(state[1], 18, 3)
        | bitnum_int_r(state[0], 18, 2)
        | bitnum_int_r(state[1], 26, 1)
        | bitnum_int_r(state[0], 26, 0)) as u8;

    output[5] = (bitnum_int_r(state[1], 1, 7)
        | bitnum_int_r(state[0], 1, 6)
        | bitnum_int_r(state[1], 9, 5)
        | bitnum_int_r(state[0], 9, 4)
        | bitnum_int_r(state[1], 17, 3)
        | bitnum_int_r(state[0], 17, 2)
        | bitnum_int_r(state[1], 25, 1)
        | bitnum_int_r(state[0], 25, 0)) as u8;

    output[4] = (bitnum_int_r(state[1], 0, 7)
        | bitnum_int_r(state[0], 0, 6)
        | bitnum_int_r(state[1], 8, 5)
        | bitnum_int_r(state[0], 8, 4)
        | bitnum_int_r(state[1], 16, 3)
        | bitnum_int_r(state[0], 16, 2)
        | bitnum_int_r(state[1], 24, 1)
        | bitnum_int_r(state[0], 24, 0)) as u8;
}

fn f(state: u32, key: &[u8; 6]) -> u32 {
    let t1 = bitnum_int_l(state, 31, 0)
        | ((state & 0xF000_0000) >> 1)
        | bitnum_int_l(state, 4, 5)
        | bitnum_int_l(state, 3, 6)
        | ((state & 0x0F00_0000) >> 3)
        | bitnum_int_l(state, 8, 11)
        | bitnum_int_l(state, 7, 12)
        | ((state & 0x00F0_0000) >> 5)
        | bitnum_int_l(state, 12, 17)
        | bitnum_int_l(state, 11, 18)
        | ((state & 0x000F_0000) >> 7)
        | bitnum_int_l(state, 16, 23);

    let t2 = bitnum_int_l(state, 15, 0)
        | ((state & 0x0000_F000) << 15)
        | bitnum_int_l(state, 20, 5)
        | bitnum_int_l(state, 19, 6)
        | ((state & 0x0000_0F00) << 13)
        | bitnum_int_l(state, 24, 11)
        | bitnum_int_l(state, 23, 12)
        | ((state & 0x0000_00F0) << 11)
        | bitnum_int_l(state, 28, 17)
        | bitnum_int_l(state, 27, 18)
        | ((state & 0x0000_000F) << 9)
        | bitnum_int_l(state, 0, 23);

    let lrgstate = [
        ((t1 >> 24) & 0xFF) as u8 ^ key[0],
        ((t1 >> 16) & 0xFF) as u8 ^ key[1],
        ((t1 >> 8) & 0xFF) as u8 ^ key[2],
        ((t2 >> 24) & 0xFF) as u8 ^ key[3],
        ((t2 >> 16) & 0xFF) as u8 ^ key[4],
        ((t2 >> 8) & 0xFF) as u8 ^ key[5],
    ];

    let s = ((SBOX1[sboxbit(lrgstate[0] >> 2)] as u32) << 28)
        | ((SBOX2[sboxbit(((lrgstate[0] & 0x03) << 4) | (lrgstate[1] >> 4))] as u32) << 24)
        | ((SBOX3[sboxbit(((lrgstate[1] & 0x0F) << 2) | (lrgstate[2] >> 6))] as u32) << 20)
        | ((SBOX4[sboxbit(lrgstate[2] & 0x3F)] as u32) << 16)
        | ((SBOX5[sboxbit(lrgstate[3] >> 2)] as u32) << 12)
        | ((SBOX6[sboxbit(((lrgstate[3] & 0x03) << 4) | (lrgstate[4] >> 4))] as u32) << 8)
        | ((SBOX7[sboxbit(((lrgstate[4] & 0x0F) << 2) | (lrgstate[5] >> 6))] as u32) << 4)
        | (SBOX8[sboxbit(lrgstate[5] & 0x3F)] as u32);

    bitnum_int_l(s, 15, 0)
        | bitnum_int_l(s, 6, 1)
        | bitnum_int_l(s, 19, 2)
        | bitnum_int_l(s, 20, 3)
        | bitnum_int_l(s, 28, 4)
        | bitnum_int_l(s, 11, 5)
        | bitnum_int_l(s, 27, 6)
        | bitnum_int_l(s, 16, 7)
        | bitnum_int_l(s, 0, 8)
        | bitnum_int_l(s, 14, 9)
        | bitnum_int_l(s, 22, 10)
        | bitnum_int_l(s, 25, 11)
        | bitnum_int_l(s, 4, 12)
        | bitnum_int_l(s, 17, 13)
        | bitnum_int_l(s, 30, 14)
        | bitnum_int_l(s, 9, 15)
        | bitnum_int_l(s, 1, 16)
        | bitnum_int_l(s, 7, 17)
        | bitnum_int_l(s, 23, 18)
        | bitnum_int_l(s, 13, 19)
        | bitnum_int_l(s, 31, 20)
        | bitnum_int_l(s, 26, 21)
        | bitnum_int_l(s, 2, 22)
        | bitnum_int_l(s, 8, 23)
        | bitnum_int_l(s, 18, 24)
        | bitnum_int_l(s, 12, 25)
        | bitnum_int_l(s, 29, 26)
        | bitnum_int_l(s, 5, 27)
        | bitnum_int_l(s, 21, 28)
        | bitnum_int_l(s, 10, 29)
        | bitnum_int_l(s, 3, 30)
        | bitnum_int_l(s, 24, 31)
}

pub fn crypt(input: &[u8; 8], output: &mut [u8; 8], key: &[[u8; 6]; 16]) {
    let mut state = [0u32; 2];
    ip(&mut state, input);

    for k in &key[..15] {
        let t = state[1];
        state[1] = f(state[1], k) ^ state[0];
        state[0] = t;
    }

    state[0] ^= f(state[1], &key[15]);
    inv_ip(&state, output);
}

pub fn triple_des_key_setup(key: &[u8], schedule: &mut [[[u8; 6]; 16]; 3], mode: i32) {
    if mode == ENCRYPT {
        key_schedule(key, &mut schedule[0], mode);
        key_schedule(&key[8..], &mut schedule[1], DECRYPT);
        key_schedule(&key[16..], &mut schedule[2], mode);
    } else {
        key_schedule(key, &mut schedule[2], mode);
        key_schedule(&key[8..], &mut schedule[1], ENCRYPT);
        key_schedule(&key[16..], &mut schedule[0], mode);
    }
}

pub fn triple_des_crypt(input: &[u8; 8], output: &mut [u8; 8], key: &[[[u8; 6]; 16]; 3]) {
    let mut buf1 = [0u8; 8];
    let mut buf2 = [0u8; 8];
    crypt(input, &mut buf1, &key[0]);
    crypt(&buf1, &mut buf2, &key[1]);
    crypt(&buf2, output, &key[2]);
}
