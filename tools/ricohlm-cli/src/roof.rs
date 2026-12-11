//! Train two small ordinal classifiers on synthetic rooftop shuttle landings.
use std::{fs, path::Path};

fn landing(launch: i16, wind: i16) -> i16 {
    (launch + wind - 1).clamp(0, 2)
}

pub fn train() -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    for threshold in [1, 2] {
        let mut w = [0i16; 3];
        // The center/calm combination is reserved for the held-out check.
        for _ in 0..96 {
            for launch in 0..3 {
                for wind in 0..3 {
                    if (launch, wind) == (1, 1) {
                        continue;
                    }
                    let x = [1, launch - 1, wind - 1];
                    let sign = if landing(launch, wind) >= threshold {
                        1
                    } else {
                        -1
                    };
                    if sign * x.iter().zip(w).map(|(a, b)| a * b).sum::<i16>() <= 0 {
                        for i in 0..3 {
                            w[i] += sign * x[i];
                        }
                    }
                }
            }
        }
        for value in [w[0] - w[1], w[0], w[0] + w[1], -w[2], 0, w[2]] {
            bytes.push(i8::try_from(value).map_err(|_| "roof feature overflow")? as u8);
        }
    }
    for launch in 0..3 {
        for wind in 0..3 {
            let prediction = decision(&bytes, launch, wind);
            if prediction != landing(launch as i16, wind as i16) as usize {
                return Err(format!("roof policy missed {launch}/{wind}"));
            }
        }
    }
    Ok(bytes)
}

pub(crate) fn decision(weights: &[u8], launch: usize, wind: usize) -> usize {
    [0, 6]
        .iter()
        .filter(|&&start| {
            i16::from(weights[start + launch] as i8) + i16::from(weights[start + 3 + wind] as i8)
                >= 0
        })
        .count()
}

pub fn stage(dir: &Path) -> Result<Vec<u8>, String> {
    let bytes = train()?;
    fs::create_dir_all(dir)
        .and_then(|_| fs::write(dir.join("roof_policy.bin"), &bytes))
        .map_err(|e| e.to_string())?;
    Ok(bytes)
}
