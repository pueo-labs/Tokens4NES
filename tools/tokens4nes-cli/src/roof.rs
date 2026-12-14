//! Train two small ordinal classifiers on synthetic rooftop shuttle landings.
use std::{fs, path::Path};

fn landing(launch: i16, wind: i16, direction: i16) -> i16 {
    (launch + direction * (wind - 1)).clamp(0, 2)
}

fn fit(omit: (i16, i16), direction: i16) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    for threshold in [1, 2] {
        let mut w = [0i16; 3];
        for _ in 0..96 {
            for launch in 0..3 {
                for wind in 0..3 {
                    if (launch, wind) == omit {
                        continue;
                    }
                    let x = [1, launch - 1, wind - 1];
                    let sign = if landing(launch, wind, direction) >= threshold {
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
    for table in bytes.as_chunks::<6>().0 {
        for &lane in &table[..3] {
            for &wind in &table[3..] {
                (lane as i8)
                    .checked_add(wind as i8)
                    .ok_or("roof score overflow")?;
            }
        }
    }
    Ok(bytes)
}

pub fn train() -> Result<Vec<u8>, String> {
    let bytes = fit((1, 1), 1)?;
    for launch in 0..3 {
        for wind in 0..3 {
            let prediction = decision(&bytes, launch, wind);
            if prediction != landing(launch as i16, wind as i16, 1) as usize {
                return Err(format!("roof policy missed {launch}/{wind}"));
            }
        }
    }
    Ok(bytes)
}

/// Rows are launch lanes, columns are pennant directions. The two explicit
/// truth tables are independent of both training labels and the wind rule.
pub(crate) fn panel() -> Result<Vec<serde_json::Value>, String> {
    let stock = train()?;
    let mut rows = Vec::new();
    for (direction, truth) in [
        (1, [0, 0, 1, 0, 1, 2, 1, 2, 2]),
        (-1, [1, 0, 0, 2, 1, 0, 2, 2, 1]),
    ] {
        let refit = fit((1, 1), direction)?;
        let mut folds = Vec::new();
        let mut scores = [0; 5];
        for (index, target) in truth.into_iter().enumerate() {
            let (lane, wind) = (index / 3, index % 3);
            let pair = (lane as i16, wind as i16);
            let fold = fit(pair, direction)?;
            let answers = [
                lane,
                landing(pair.0, pair.1, direction) as usize,
                decision(&stock, lane, wind),
                decision(&refit, lane, wind),
                decision(&fold, lane, wind),
            ];
            if answers[1] != target || answers[3] != target {
                return Err(format!(
                    "roof rule or refit missed {direction}/{lane}/{wind}"
                ));
            }
            for (count, answer) in scores.iter_mut().zip(answers) {
                *count += i32::from(answer == target);
            }
            folds.push(answers[4]);
        }
        let [launch_only, wind_aware, frozen, retrained, held_out] = scores;
        rows.push(serde_json::json!({
            "wind_sign":direction, "targets":truth, "held_out_predictions":folds,
            "correct":{"launch_only":launch_only,"wind_aware":wind_aware,
                "frozen":frozen,"retrained":retrained,"held_out":held_out}
        }));
    }
    Ok(rows)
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

#[cfg(test)]
mod tests {
    #[test]
    fn changed_wind_requires_adaptation() {
        let rows = super::panel().unwrap();
        assert_eq!(rows[0]["correct"]["frozen"], 9);
        assert_eq!(rows[1]["correct"]["frozen"], 3);
        assert_eq!(
            rows[0]["held_out_predictions"],
            serde_json::json!([0, 0, 1, 0, 1, 2, 2, 2, 2])
        );
        assert_eq!(
            rows[1]["held_out_predictions"],
            serde_json::json!([2, 0, 0, 2, 1, 0, 2, 2, 1])
        );
        for row in rows {
            assert_eq!(row["correct"]["launch_only"], 5);
            assert_eq!(row["correct"]["retrained"], 9);
            assert_eq!(row["correct"]["wind_aware"], 9);
        }
    }
}
