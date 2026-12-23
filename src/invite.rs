//! An invitation carries only a private IPv4 address. It never authorises a connection.
use core::net::Ipv4Addr;
const PREFIX: &str = "palco://join/";
pub fn address(input: &str) -> Option<Ipv4Addr> {
    let ip = input.strip_prefix(PREFIX)?.parse::<Ipv4Addr>().ok()?;
    ip.is_private().then_some(ip)
}
/// Fixed QR Model 2, version 2-L, byte mode and mask 0. Capacity 32 bytes.
/// The longest IPv4 invitation is 28 bytes. No network service sees the address.
pub fn matrix(ip: Ipv4Addr) -> [[bool; 25]; 25] {
    let msg = format!("{PREFIX}{ip}");
    let mut data = [0u8; 44];
    data[0] = 0x40 | (msg.len() as u8 >> 4);
    data[1] = (msg.len() as u8) << 4;
    for (i, b) in msg.bytes().enumerate() {
        data[i + 1] |= b >> 4;
        data[i + 2] = b << 4;
    }
    for (i, b) in data[msg.len() + 2..34].iter_mut().enumerate() {
        *b = [236, 17][i % 2];
    }
    let mut check = [0u8; 10];
    for b in &data[..34] {
        let factor = b ^ check[0];
        check.rotate_left(1);
        check[9] = 0;
        for (out, k) in check.iter_mut().zip([216u8, 194, 159, 111, 199, 94, 95, 113, 157, 193]) {
            let mut x = factor;
            for bit in 0..8 {
                if k & (1 << bit) != 0 {
                    *out ^= x
                }
                x = (x << 1) ^ if x >= 128 { 29 } else { 0 };
            }
        }
    }
    data[34..].copy_from_slice(&check);
    let mut grid = [[None; 25]; 25];
    for i in 0..25 {
        grid[i][6] = Some(i % 2 == 0);
        grid[6][i] = Some(i % 2 == 0);
    }
    for (cx, cy) in [(3i32, 3i32), (21, 3), (3, 21), (18, 18)] {
        let radius = if cx == 18 { 2 } else { 4 };
        for dy in -radius..=radius {
            for dx in -radius..=radius {
                let (x, y) = ((cx + dx) as usize, (cy + dy) as usize);
                if x < 25 && y < 25 {
                    let d = dx.abs().max(dy.abs());
                    grid[y][x] = Some(if radius == 2 { d != 1 } else { d != 2 && d != 4 });
                }
            }
        }
    }
    for i in 0..15 {
        let bit = Some(0x77c4 & (1 << i) != 0);
        match i {
            0..=5 => grid[i][8] = bit,
            6 => grid[7][8] = bit,
            7 => grid[8][8] = bit,
            8 => grid[8][7] = bit,
            _ => grid[8][14 - i] = bit,
        }
        if i < 8 {
            grid[8][24 - i] = bit
        } else {
            grid[10 + i][8] = bit
        }
    }
    grid[17][8] = Some(true);
    let mut n = 0;
    for pair in 0..12 {
        let right = 24 - 2 * pair - usize::from(pair >= 9);
        for row in 0..25 {
            let y = if pair % 2 == 0 { 24 - row } else { row };
            for x in [right, right - 1] {
                if grid[y][x].is_none() {
                    let value = n < 352 && data[n / 8] & (128 >> (n % 8)) != 0;
                    grid[y][x] = Some(value ^ ((x + y) % 2 == 0));
                    n += 1;
                }
            }
        }
    }
    debug_assert_eq!(n, 359);
    grid.map(|row| row.map(Option::unwrap))
}

#[cfg(test)]
mod tests {
    use super::*;
    // Reference matrix from qrcode-terminal, version 2-L, mask 0.
    #[test]
    fn invitation_modules_match_reference() {
        let expected = [
            0b1111111001001001101111111u32,
            0b1000001000111101001000001u32,
            0b1011101011101001001011101u32,
            0b1011101001110000001011101u32,
            0b1011101000100001101011101u32,
            0b1000001001000011001000001u32,
            0b1111111010101010101111111u32,
            0b0000000011101100000000000u32,
            0b1110111110110110011000100u32,
            0b1010110100110010011000111u32,
            0b0011011001000010010000111u32,
            0b1001110100010101001110000u32,
            0b0010101010001111011000001u32,
            0b0001000000011000011001011u32,
            0b1010011101011100000101011u32,
            0b0110110010001101000010010u32,
            0b1001001010011110111110001u32,
            0b0000000011010110100010101u32,
            0b1111111011000011101011011u32,
            0b1000001011100111100011000u32,
            0b1011101010000110111111000u32,
            0b1011101001100110100111100u32,
            0b1011101010101011000010001u32,
            0b1000001010001101101011010u32,
            0b1111111011111110100100011u32,
        ];
        let rows = matrix(Ipv4Addr::new(192, 168, 10, 3)).map(|row| row.into_iter().fold(0u32, |acc, v| acc * 2 + u32::from(v)));
        assert_eq!(rows, expected);
    }
    #[test]
    fn invitations_are_local_and_have_no_credentials_or_port() {
        assert_eq!(address("palco://join/192.168.10.3"), Some(Ipv4Addr::new(192, 168, 10, 3)));
        for x in ["127.0.0.1", "1.1.1.1", "10.0.0.1:22", "foo@10.0.0.1", "192.168.2.2/a"] {
            assert!(address(&format!("{PREFIX}{x}")).is_none())
        }
    }
}
