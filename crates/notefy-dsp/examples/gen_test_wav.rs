//! Deterministic synthetic WAV generator for pitch-detection testing.
//!
//! Usage:
//!   gen_test_wav --kind {sine|saw|pluck|piano|melody} --freq <Hz> --dur <s> --rate <Hz> --out <file>
//!                [--melody "E2:0.5,G2:0.5,A2:0.5"] [--chord "C4,E4,G4"] [--float]

use notefy_dsp::midi_to_hz;
use std::f64::consts::PI;
use std::process;

struct Xorshift64(u64);

impl Xorshift64 {
    fn new() -> Self {
        Self(0x9E37_79B9_7F4A_7C15)
    }

    fn next_f64(&mut self) -> f64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        // Map to [-1.0, 1.0].
        (x as f64 / u64::MAX as f64) * 2.0 - 1.0
    }
}

fn gen_sine(freq: f64, dur: f64, rate: u32, amp: f64) -> Vec<f32> {
    let n = (dur * rate as f64).round().max(0.0) as usize;
    let mut out = Vec::with_capacity(n);
    let step = 2.0 * PI * freq / rate as f64;
    for i in 0..n {
        out.push((amp * (step * i as f64).sin()) as f32);
    }
    out
}

fn gen_saw(freq: f64, dur: f64, rate: u32, amp: f64) -> Vec<f32> {
    let n = (dur * rate as f64).round().max(0.0) as usize;
    let max_h = (((rate as f64 * 0.45) / freq).floor() as usize).clamp(1, 64);
    let mut out = vec![0.0f32; n];
    let base = 2.0 * PI * freq / rate as f64;
    let scale = amp * 2.0 / PI;
    for (i, sample) in out.iter_mut().enumerate() {
        let phase = base * i as f64;
        let mut s = 0.0;
        for h in 1..=max_h {
            s += (phase * h as f64).sin() / h as f64;
        }
        *sample = (s * scale).clamp(-1.0, 1.0) as f32;
    }
    out
}

fn gen_pluck(freq: f64, dur: f64, rate: u32, amp: f64) -> Vec<f32> {
    let n = (dur * rate as f64).round().max(0.0) as usize;
    if n == 0 || freq <= 0.0 {
        return Vec::new();
    }
    // 2-point lowpass adds 0.5 sample delay; split remaining delay into integer + [0.5, 1.5) allpass.
    let total_delay = (rate as f64 / freq - 0.5).max(2.5);
    let mut delay_int = total_delay.floor() as usize;
    let mut frac = total_delay - delay_int as f64;
    if frac < 0.5 && delay_int > 2 {
        delay_int -= 1;
        frac += 1.0;
    }
    let ap_c = (1.0 - frac) / (1.0 + frac);

    let mut rng = Xorshift64::new();
    let mut buf = vec![0.0f64; delay_int];
    let mut mean = 0.0;
    for s in &mut buf {
        *s = rng.next_f64();
        mean += *s;
    }
    mean /= delay_int as f64;
    for s in &mut buf {
        *s = (*s - mean) * amp;
    }

    // Target ~18 dB decay across the duration so both bass and treble plucks sustain clearly.
    let decay = 10.0_f64
        .powf(-18.0 / (20.0 * dur.max(0.5) * freq))
        .clamp(0.990, 0.9996);

    let mut out = Vec::with_capacity(n);
    let mut idx = 0usize;
    let mut prev_lp = 0.0;
    let mut prev_ap_in = 0.0;
    let mut prev_ap_out = 0.0;
    for _ in 0..n {
        let cur = buf[idx];
        out.push(cur.clamp(-1.0, 1.0) as f32);
        let lp = 0.5 * (cur + prev_lp);
        prev_lp = cur;
        let ap = ap_c * lp + prev_ap_in - ap_c * prev_ap_out;
        prev_ap_in = lp;
        prev_ap_out = ap;
        buf[idx] = ap * decay;
        idx = (idx + 1) % delay_int;
    }
    out
}

fn gen_piano(freq: f64, dur: f64, rate: u32, amp: f64) -> Vec<f32> {
    let n = (dur * rate as f64).round().max(0.0) as usize;
    // Below ~100 Hz piano strings have a weak fundamental and strong upper partials.
    let weights: &[f64] = if freq < 100.0 {
        &[0.2, 1.0, 0.8, 0.6, 0.4, 0.25]
    } else {
        &[1.0, 0.6, 0.4, 0.25, 0.15, 0.1]
    };
    let weight_sum: f64 = weights.iter().sum();
    let attack_samples = (0.005 * rate as f64).max(1.0);
    let nyquist = rate as f64 * 0.48;
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let t = i as f64 / rate as f64;
        let attack = (i as f64 / attack_samples).min(1.0);
        let mut s = 0.0;
        for (idx, &w) in weights.iter().enumerate() {
            let h = (idx + 1) as f64;
            let f = freq * h;
            if f >= nyquist {
                break;
            }
            let env = (-t * (0.35 + 0.25 * h)).exp();
            s += w * env * (2.0 * PI * f * t).sin();
        }
        out.push((amp * attack * s / weight_sum).clamp(-1.0, 1.0) as f32);
    }
    out
}

fn gen_kind(kind: &str, freq: f64, dur: f64, rate: u32, amp: f64) -> Option<Vec<f32>> {
    match kind {
        "sine" => Some(gen_sine(freq, dur, rate, amp)),
        "saw" => Some(gen_saw(freq, dur, rate, amp)),
        "pluck" => Some(gen_pluck(freq, dur, rate, amp)),
        "piano" => Some(gen_piano(freq, dur, rate, amp)),
        _ => None,
    }
}

fn parse_chord(spec: &str) -> Result<Vec<f64>, String> {
    let mut freqs = Vec::new();
    for part in spec.split(',') {
        let token = part.trim();
        if token.is_empty() {
            continue;
        }
        match parse_note_hz(token)? {
            Some(freq) => freqs.push(freq),
            None => return Err("--chord must not contain rests".to_string()),
        }
    }
    if freqs.is_empty() {
        return Err("--chord is empty".to_string());
    }
    Ok(freqs)
}

fn gen_chord(freqs: &[f64], kind: &str, dur: f64, rate: u32, amp: f64) -> Result<Vec<f32>, String> {
    let voice_amp = amp / freqs.len() as f64;
    let mut out = vec![0.0f32; (dur * rate as f64).round().max(0.0) as usize];
    for &freq in freqs {
        let voice = gen_kind(kind, freq, dur, rate, voice_amp)
            .ok_or_else(|| format!("unsupported --kind '{kind}' for --chord"))?;
        for (dst, s) in out.iter_mut().zip(voice) {
            *dst = (*dst + s).clamp(-1.0, 1.0);
        }
    }
    Ok(out)
}

fn parse_note_hz(token: &str) -> Result<Option<f64>, String> {
    let s = token.trim();
    if s.eq_ignore_ascii_case("r") || s.eq_ignore_ascii_case("rest") {
        return Ok(None);
    }
    let bytes = s.as_bytes();
    if bytes.len() < 2 {
        return Err(format!("invalid note '{s}'"));
    }
    let base: i32 = match bytes[0].to_ascii_uppercase() {
        b'C' => 0,
        b'D' => 2,
        b'E' => 4,
        b'F' => 5,
        b'G' => 7,
        b'A' => 9,
        b'B' => 11,
        _ => return Err(format!("invalid note letter in '{s}'")),
    };
    let (acc, rest) = match bytes[1] {
        b'#' => (1, &s[2..]),
        b'b' | b'B' => (-1, &s[2..]),
        _ => (0, &s[1..]),
    };
    let octave: i32 = rest
        .parse()
        .map_err(|_| format!("invalid octave in note '{s}'"))?;
    let midi = (octave + 1) * 12 + base + acc;
    if !(0..=127).contains(&midi) {
        return Err(format!("note '{s}' out of MIDI range 0..=127"));
    }
    Ok(Some(midi_to_hz(midi as f32, 440.0) as f64))
}

fn gen_melody(spec: &str, rate: u32, amp: f64) -> Result<Vec<f32>, String> {
    let mut out = Vec::new();
    let fade_samples = (0.01 * rate as f64) as usize;
    for part in spec.split(',').filter(|p| !p.trim().is_empty()) {
        let (note_str, dur_str) = part
            .split_once(':')
            .ok_or_else(|| format!("expected NOTE:DUR in '{part}'"))?;
        let dur: f64 = dur_str
            .trim()
            .parse()
            .map_err(|_| format!("invalid duration '{dur_str}'"))?;
        if !dur.is_finite() || dur <= 0.0 {
            return Err(format!("duration must be > 0 in '{part}'"));
        }
        match parse_note_hz(note_str)? {
            None => {
                let n = (dur * rate as f64).round() as usize;
                out.resize(out.len() + n, 0.0);
            }
            Some(freq) => {
                let mut seg = gen_piano(freq, dur, rate, amp);
                let fade = fade_samples.min(seg.len());
                let len = seg.len();
                for (i, s) in seg[len - fade..].iter_mut().enumerate() {
                    *s *= 1.0 - (i as f32 / fade as f32);
                }
                out.extend_from_slice(&seg);
            }
        }
    }
    Ok(out)
}

fn write_wav(path: &str, samples: &[f32], rate: u32, float_wav: bool) -> Result<(), String> {
    let spec = if float_wav {
        hound::WavSpec {
            channels: 1,
            sample_rate: rate,
            bits_per_sample: 32,
            sample_format: hound::SampleFormat::Float,
        }
    } else {
        hound::WavSpec {
            channels: 1,
            sample_rate: rate,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        }
    };
    let mut writer = hound::WavWriter::create(path, spec)
        .map_err(|e| format!("failed to create {path}: {e}"))?;
    if float_wav {
        for &s in samples {
            writer
                .write_sample(s)
                .map_err(|e| format!("write error: {e}"))?;
        }
    } else {
        for &s in samples {
            let v = (s.clamp(-1.0, 1.0) * i16::MAX as f32).round() as i16;
            writer
                .write_sample(v)
                .map_err(|e| format!("write error: {e}"))?;
        }
    }
    writer
        .finalize()
        .map_err(|e| format!("finalize error: {e}"))
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut kind: Option<String> = None;
    let mut freq = 440.0f64;
    let mut dur = 2.0f64;
    let mut rate = 48000u32;
    let mut out_path: Option<String> = None;
    let mut melody: Option<String> = None;
    let mut chord_spec: Option<String> = None;
    let mut float_wav = false;

    let mut i = 0;
    while i < args.len() {
        let next = |idx: &mut usize, flag: &str| -> String {
            *idx += 1;
            args.get(*idx).cloned().unwrap_or_else(|| {
                eprintln!("missing value for {flag}");
                process::exit(2);
            })
        };
        match args[i].as_str() {
            "--kind" => kind = Some(next(&mut i, "--kind")),
            "--freq" => {
                let v = next(&mut i, "--freq");
                freq = v.parse().unwrap_or_else(|_| {
                    eprintln!("invalid --freq '{v}'");
                    process::exit(2);
                });
            }
            "--dur" => {
                let v = next(&mut i, "--dur");
                dur = v.parse().unwrap_or_else(|_| {
                    eprintln!("invalid --dur '{v}'");
                    process::exit(2);
                });
            }
            "--rate" => {
                let v = next(&mut i, "--rate");
                rate = v.parse().unwrap_or_else(|_| {
                    eprintln!("invalid --rate '{v}'");
                    process::exit(2);
                });
            }
            "--out" => out_path = Some(next(&mut i, "--out")),
            "--melody" => melody = Some(next(&mut i, "--melody")),
            "--chord" => chord_spec = Some(next(&mut i, "--chord")),
            "--float" => float_wav = true,
            other => {
                eprintln!("unknown argument '{other}'");
                process::exit(2);
            }
        }
        i += 1;
    }

    let out_path = out_path.unwrap_or_else(|| {
        eprintln!("usage: gen_test_wav --kind {{sine|saw|pluck|piano|melody}} --freq <Hz> --dur <s> --rate <Hz> --out <file> [--melody \"E2:0.5,...\"] [--chord \"C4,E4,G4\"] [--float]");
        process::exit(2);
    });
    if rate == 0 || !dur.is_finite() || dur <= 0.0 || !freq.is_finite() || freq <= 0.0 {
        eprintln!("invalid numeric parameters: rate={rate} dur={dur} freq={freq}");
        process::exit(2);
    }

    let kind_str = kind.unwrap_or_else(|| {
        if melody.is_some() {
            "melody".to_string()
        } else if chord_spec.is_some() {
            "piano".to_string()
        } else {
            "sine".to_string()
        }
    });

    let amp = 0.7;
    let samples = if let Some(spec) = chord_spec {
        if kind_str == "melody" {
            eprintln!("--kind melody cannot be combined with --chord");
            process::exit(2);
        }
        let freqs = parse_chord(&spec).unwrap_or_else(|e| {
            eprintln!("{e}");
            process::exit(2);
        });
        gen_chord(&freqs, &kind_str, dur, rate, amp).unwrap_or_else(|e| {
            eprintln!("{e}");
            process::exit(2);
        })
    } else {
        match kind_str.as_str() {
            "melody" => {
                let spec = melody.unwrap_or_else(|| {
                    eprintln!("--melody is required when --kind melody");
                    process::exit(2);
                });
                gen_melody(&spec, rate, amp).unwrap_or_else(|e| {
                    eprintln!("{e}");
                    process::exit(2);
                })
            }
            other => gen_kind(other, freq, dur, rate, amp).unwrap_or_else(|| {
                eprintln!("unsupported --kind '{other}' (expected sine|saw|pluck|piano|melody)");
                process::exit(2);
            }),
        }
    };

    if let Err(e) = write_wav(&out_path, &samples, rate, float_wav) {
        eprintln!("{e}");
        process::exit(2);
    }
}
