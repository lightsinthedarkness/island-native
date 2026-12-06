use qrcode::QrCode;
use std::f64::consts::PI;

/// Pure-Rust in-place radix-2 Cooley-Tukey FFT (power-of-two length).
fn fft_in_place(re: &mut [f64], im: &mut [f64]) {
    let n = re.len();
    debug_assert_eq!(n, im.len());
    debug_assert!(n.is_power_of_two());

    // Bit-reversal permutation
    let mut j = 0usize;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j ^= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }

    let mut len = 2usize;
    while len <= n {
        let ang = -2.0 * PI / (len as f64);
        let wlen_re = ang.cos();
        let wlen_im = ang.sin();
        let half = len >> 1;
        let mut i = 0;
        while i < n {
            let mut w_re = 1.0_f64;
            let mut w_im = 0.0_f64;
            for k in 0..half {
                let u_re = re[i + k];
                let u_im = im[i + k];
                let v_re = re[i + k + half] * w_re - im[i + k + half] * w_im;
                let v_im = re[i + k + half] * w_im + im[i + k + half] * w_re;
                re[i + k] = u_re + v_re;
                im[i + k] = u_im + v_im;
                re[i + k + half] = u_re - v_re;
                im[i + k + half] = u_im - v_im;
                let next_re = w_re * wlen_re - w_im * wlen_im;
                w_im = w_re * wlen_im + w_im * wlen_re;
                w_re = next_re;
            }
            i += len;
        }
        len <<= 1;
    }
}

/// Compute `band_count` (default 12) log-spaced normalized `[0.0, 1.0]` FFT spectrum bands from PCM samples.
/// Ported from v2 `AudioFftService.ComputeBands`.
pub fn compute_fft_bands(samples: &[f64], band_count: usize) -> Vec<f32> {
    let mut bands = vec![0.0_f32; band_count];
    if samples.len() < 64 || band_count == 0 {
        return bands;
    }
    let n = samples.len().next_power_of_two().min(1024);
    let mut re = vec![0.0_f64; n];
    let mut im = vec![0.0_f64; n];
    let copy_len = samples.len().min(n);
    // Apply Hann window
    let denom = (copy_len.saturating_sub(1)).max(1) as f64;
    for i in 0..copy_len {
        let w = 0.5 * (1.0 - (2.0 * PI * (i as f64) / denom).cos());
        re[i] = samples[i] * w;
    }
    fft_in_place(&mut re, &mut im);

    let inv_n = 1.0 / (n as f64);
    let max_bin = (n / 2).min(180);
    if max_bin <= band_count {
        return bands;
    }
    let mag = |bin: usize| -> f64 { (re[bin] * re[bin] + im[bin] * im[bin]).sqrt() * inv_n };
    for i in 0..band_count {
        let y1 = (i as f64) / (band_count as f64);
        let y2 = ((i + 1) as f64) / (band_count as f64);
        let lo = (max_bin as f64).powf(y1).max(1.0) as usize;
        let hi = ((max_bin as f64).powf(y2) as usize).clamp(lo + 1, max_bin);
        let mut sum = 0.0;
        for bin in lo..hi {
            sum += mag(bin);
        }
        let avg = sum / ((hi - lo) as f64);
        let v = ((1.0 + avg * 180.0).log10() / 1.45).clamp(0.0, 1.0) as f32;
        bands[i] = v;
    }
    bands
}

/// Generate a QR code boolean matrix (`size x size`) for AirDrop local share or Telegram QR login.
pub fn build_qr_matrix(text: &str) -> Option<(usize, Vec<bool>)> {
    let code = QrCode::new(text.as_bytes()).ok()?;
    let size = code.width();
    let modules = code
        .to_colors()
        .into_iter()
        .map(|c| c == qrcode::Color::Dark)
        .collect();
    Some((size, modules))
}
