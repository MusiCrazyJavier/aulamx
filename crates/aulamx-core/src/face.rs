// SPDX-License-Identifier: GPL-3.0-or-later
//! Reconocimiento facial 100 % local con YuNet (detección) y SFace (embeddings).
//!
//! - YuNet: OpenCV Zoo, licencia MIT.
//! - SFace: OpenCV Zoo, licencia Apache-2.0 (versión ONNX con inicializadores
//!   corregidos; ver `docs/sep/README.md` y `scripts/prepare_models.py`).
//!
//! Los modelos van embebidos en el binario para que nunca se necesite internet.
//! Solo se almacenan vectores de 128 dimensiones normalizados; no se guardan fotos.

use std::time::Instant;

use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use image::imageops::FilterType;
use image::RgbImage;
use ort::inputs;
use ort::session::builder::GraphOptimizationLevel;
use ort::session::Session;
use ort::value::Tensor;

use crate::error::{AppError, AppResult};
use crate::models::{FaceMatch, FaceRecognizeResponse};

static YUNET_ONNX: &[u8] = include_bytes!("../../../models/face_detection_yunet_2026may.onnx");
static SFACE_ONNX: &[u8] = include_bytes!("../../../models/face_recognition_sface_2021dec.onnx");

const MODELO_ID: &str = "sface_2021dec+yunet_2026may";
const DET_CONF: f32 = 0.6;
const NMS_IOU: f32 = 0.3;
const MAX_SIDE: u32 = 960;

#[derive(Debug, Clone)]
pub struct DetectedFace {
    pub score: f32,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    /// Cinco puntos: ojo derecho, ojo izquierdo, nariz, comisura derecha, comisura izquierda
    /// (en coordenadas de la imagen ORIGINAL).
    pub landmarks: [[f32; 2]; 5],
}

pub struct FaceEngine {
    _env: ort::environment::Environment,
    yunet: Session,
    sface: Session,
}

impl FaceEngine {
    pub fn load() -> AppResult<Self> {
        let env = ort::init()
            .with_name("aulamx-face")
            .build()
            .map_err(|e| AppError::Internal(format!("ONNX Runtime: {e}")))?;
        let yunet = Session::builder(&env)
            .map_err(|e| AppError::Internal(format!("sesión YuNet: {e}")))?
            .with_optimization_level(GraphOptimizationLevel::Level3)
            .map_err(|e| AppError::Internal(format!("optimización YuNet: {e}")))?
            .with_intra_threads(2)
            .map_err(|e| AppError::Internal(format!("hilos YuNet: {e}")))?
            .commit_from_memory(YUNET_ONNX)
            .map_err(|e| AppError::Internal(format!("carga YuNet: {e}")))?;
        let sface = Session::builder(&env)
            .map_err(|e| AppError::Internal(format!("sesión SFace: {e}")))?
            .with_optimization_level(GraphOptimizationLevel::Level3)
            .map_err(|e| AppError::Internal(format!("optimización SFace: {e}")))?
            .with_intra_threads(2)
            .map_err(|e| AppError::Internal(format!("hilos SFace: {e}")))?
            .commit_from_memory(SFACE_ONNX)
            .map_err(|e| AppError::Internal(format!("carga SFace: {e}")))?;
        Ok(Self { _env: env, yunet, sface })
    }

    pub fn model_id() -> &'static str {
        MODELO_ID
    }

    /// Detecta rostros en una imagen RGB.
    pub fn detect(&mut self, rgb: &RgbImage) -> AppResult<Vec<DetectedFace>> {
        let (ow, oh) = rgb.dimensions();
        if ow < 32 || oh < 32 {
            return Ok(vec![]);
        }
        let scale = if ow.max(oh) > MAX_SIDE {
            MAX_SIDE as f32 / ow.max(oh) as f32
        } else {
            1.0
        };
        let rw = ((ow as f32 * scale).round() as u32).max(32);
        let rh = ((oh as f32 * scale).round() as u32).max(32);
        let small = if scale < 1.0 {
            image::imageops::resize(rgb, rw, rh, FilterType::Triangle)
        } else {
            rgb.clone()
        };
        let pw = ((rw - 1) / 32 + 1) * 32;
        let ph = ((rh - 1) / 32 + 1) * 32;
        let (sw, sh) = small.dimensions();
        let mut data = vec![0f32; 3 * (pw * ph) as usize];
        let plane = (pw * ph) as usize;
        // YuNet espera BGR en [0,255]; el relleno inferior/derecho es cero.
        for y in 0..sh {
            for x in 0..sw {
                let p = small.get_pixel(x, y);
                let idx = (y * pw + x) as usize;
                data[idx] = p[2] as f32;
                data[plane + idx] = p[1] as f32;
                data[2 * plane + idx] = p[0] as f32;
            }
        }
        let tensor = Tensor::from_array(([1usize, 3, ph as usize, pw as usize], data))
            .map_err(|e| AppError::Internal(format!("tensor YuNet: {e}")))?;
        let outputs = self
            .yunet
            .run(inputs!["input" => tensor])
            .map_err(|e| AppError::Internal(format!("inferencia YuNet: {e}")))?;

        let mut faces: Vec<DetectedFace> = Vec::new();
        let sx = ow as f32 / sw as f32;
        let sy = oh as f32 / sh as f32;
        for stride in [8usize, 16, 32] {
            let cols = (pw as usize) / stride;
            let rows = (ph as usize) / stride;
            let count = rows * cols;
            let cls = extract_f32(&outputs, &format!("cls_{stride}"))?;
            let obj = extract_f32(&outputs, &format!("obj_{stride}"))?;
            let bbox = extract_f32(&outputs, &format!("bbox_{stride}"))?;
            let kps = extract_f32(&outputs, &format!("kps_{stride}"))?;
            if cls.len() < count || obj.len() < count || bbox.len() < count * 4 || kps.len() < count * 10 {
                return Err(AppError::Internal(format!("salida YuNet inesperada para stride {stride}")));
            }
            for idx in 0..count {
                let cs = cls[idx].clamp(0.0, 1.0);
                let os = obj[idx].clamp(0.0, 1.0);
                let score = (cs * os).sqrt();
                if score < DET_CONF {
                    continue;
                }
                let r = (idx / cols) as f32;
                let c = (idx % cols) as f32;
                let st = stride as f32;
                let bb = idx * 4;
                let cx = (c + bbox[bb]) * st;
                let cy = (r + bbox[bb + 1]) * st;
                let w = bbox[bb + 2].exp() * st;
                let h = bbox[bb + 3].exp() * st;
                let kp = idx * 10;
                let mut landmarks = [[0f32; 2]; 5];
                for n in 0..5 {
                    let lx = (kps[kp + 2 * n] + c) * st;
                    let ly = (kps[kp + 2 * n + 1] + r) * st;
                    landmarks[n] = [lx * sx, ly * sy];
                }
                faces.push(DetectedFace {
                    score,
                    x: (cx - w / 2.0) * sx,
                    y: (cy - h / 2.0) * sy,
                    w: w * sx,
                    h: h * sy,
                    landmarks,
                });
            }
        }
        // NMS
        faces.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(std::cmp::Ordering::Equal));
        let mut kept: Vec<DetectedFace> = Vec::new();
        for f in faces {
            if kept.iter().all(|k| iou(f.x, f.y, f.w, f.h, k.x, k.y, k.w, k.h) <= NMS_IOU) {
                kept.push(f);
                if kept.len() >= 50 {
                    break;
                }
            }
        }
        Ok(kept)
    }

    /// Alinea y extrae el embedding normalizado de un rostro detectado.
    pub fn embed(&mut self, rgb: &RgbImage, landmarks: &[[f32; 2]; 5]) -> AppResult<Vec<f32>> {
        let aligned = align_face(rgb, landmarks);
        // SFace espera RGB en [0,255] (sin normalizar a 0..1).
        let mut data = vec![0f32; 3 * 112 * 112];
        let plane = 112 * 112;
        for i in 0..plane {
            data[i] = aligned[i * 3];
            data[plane + i] = aligned[i * 3 + 1];
            data[2 * plane + i] = aligned[i * 3 + 2];
        }
        let tensor = Tensor::from_array(([1usize, 3, 112, 112], data))
            .map_err(|e| AppError::Internal(format!("tensor SFace: {e}")))?;
        let outputs = self
            .sface
            .run(inputs!["data" => tensor])
            .map_err(|e| AppError::Internal(format!("inferencia SFace: {e}")))?;
        let feat = extract_f32(&outputs, "fc1")?;
        if feat.len() < 128 {
            return Err(AppError::Internal("salida SFace inesperada".into()));
        }
        Ok(normalize(&feat[..128]))
    }

    /// Detecta todos los rostros y devuelve sus embeddings normalizados.
    pub fn detect_and_embed(&mut self, rgb: &RgbImage) -> AppResult<Vec<(DetectedFace, Vec<f32>)>> {
        let faces = self.detect(rgb)?;
        let mut out = Vec::with_capacity(faces.len());
        for f in faces {
            let e = self.embed(rgb, &f.landmarks)?;
            out.push((f, e));
        }
        Ok(out)
    }

    /// Reconoce rostros contra las plantillas dadas (una o varias por alumno).
    /// Devuelve una coincidencia por rostro detectado que supere el umbral.
    /// Si la mejor y la segunda mejor coincidencia de alumnos distintos están
    /// demasiado cerca (margen), la lectura se considera ambigua y no se propone.
    pub fn recognize(
        &mut self,
        rgb: &RgbImage,
        plantillas: &[(i64, String, Vec<f32>)],
        umbral: f32,
        margen: f32,
    ) -> AppResult<FaceRecognizeResponse> {
        let start = Instant::now();
        let margen = margen.clamp(0.0, 0.30);
        let faces = self.detect_and_embed(rgb)?;
        let mut coincidencias = Vec::new();
        let mut ambiguas = 0i64;
        for (face, emb) in &faces {
            let mut por_alumno: Vec<(i64, String, f32)> = Vec::new();
            for (sid, nombre, tpl) in plantillas {
                let sim = cosine(emb, tpl);
                if let Some(existing) = por_alumno.iter_mut().find(|x| x.0 == *sid) {
                    if sim > existing.2 {
                        existing.2 = sim;
                    }
                } else {
                    por_alumno.push((*sid, nombre.clone(), sim));
                }
            }
            por_alumno.sort_by(|a, b| b.2.partial_cmp(&a.2).unwrap_or(std::cmp::Ordering::Equal));
            let Some(best) = por_alumno.first() else { continue };
            if best.2 < umbral {
                continue;
            }
            let ambiguo = por_alumno
                .get(1)
                .map(|second| best.2 - second.2 < margen)
                .unwrap_or(false);
            if ambiguo {
                ambiguas += 1;
                continue;
            }
            coincidencias.push(FaceMatch {
                student_id: best.0,
                nombre: best.1.clone(),
                similitud: ((best.2 as f64) * 1000.0).round() / 1000.0,
                x: face.x as f64,
                y: face.y as f64,
                w: face.w as f64,
                h: face.h as f64,
            });
        }
        Ok(FaceRecognizeResponse {
            caras_detectadas: faces.len() as i64,
            coincidencias,
            coincidencias_ambiguas: ambiguas,
            umbral: umbral as f64,
            ms: start.elapsed().as_millis() as u64,
        })
    }

    /// Embedding para inscripción: exige exactamente un rostro claro.
    pub fn embed_for_enrollment(&mut self, rgb: &RgbImage) -> AppResult<(Vec<f32>, f32)> {
        let faces = self.detect(rgb)?;
        if faces.is_empty() {
            return Err(AppError::BadRequest(
                "No se detectó un rostro. Acerca al alumno, mejora la luz y evita contraluz.".into(),
            ));
        }
        if faces.len() > 1 {
            return Err(AppError::BadRequest(
                "Se detectó más de un rostro. Para inscribir, solo debe aparecer el alumno en cámara.".into(),
            ));
        }
        let f = &faces[0];
        if f.score < 0.7 {
            return Err(AppError::BadRequest(
                "La imagen del rostro no tiene suficiente calidad. Intenta de nuevo con mejor luz y enfoque.".into(),
            ));
        }
        let emb = self.embed(rgb, &f.landmarks)?;
        Ok((emb, f.score as f32))
    }
}

fn extract_f32<'a>(outputs: &'a ort::session::SessionOutputs<'_>, name: &str) -> AppResult<&'a [f32]> {
    let (_, data) = outputs[name]
        .try_extract_tensor::<f32>()
        .map_err(|e| AppError::Internal(format!("salida {name}: {e}")))?;
    Ok(data)
}

pub fn iou(ax: f32, ay: f32, aw: f32, ah: f32, bx: f32, by: f32, bw: f32, bh: f32) -> f32 {
    let x1 = ax.max(bx);
    let y1 = ay.max(by);
    let x2 = (ax + aw).min(bx + bw);
    let y2 = (ay + ah).min(by + bh);
    let inter = (x2 - x1).max(0.0) * (y2 - y1).max(0.0);
    let union = aw * ah + bw * bh - inter;
    if union <= 0.0 {
        0.0
    } else {
        inter / union
    }
}

pub fn normalize(v: &[f32]) -> Vec<f32> {
    let norm = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    if norm <= 1e-12 {
        vec![0.0; v.len()]
    } else {
        v.iter().map(|x| x / norm).collect()
    }
}

pub fn cosine(a: &[f32], b: &[f32]) -> f32 {
    let n = a.len().min(b.len());
    if n == 0 {
        return 0.0;
    }
    let mut dot = 0f32;
    let mut na = 0f32;
    let mut nb = 0f32;
    for i in 0..n {
        dot += a[i] * b[i];
        na += a[i] * a[i];
        nb += b[i] * b[i];
    }
    let den = (na.sqrt() * nb.sqrt()).max(1e-12);
    dot / den
}

fn bilinear(img: &RgbImage, x: f32, y: f32) -> [f32; 3] {
    let (w, h) = img.dimensions();
    if x < -1.0 || y < -1.0 || x > w as f32 || y > h as f32 {
        return [0.0; 3];
    }
    let x0 = x.floor() as i32;
    let y0 = y.floor() as i32;
    let fx = x - x0 as f32;
    let fy = y - y0 as f32;
    let get = |xx: i32, yy: i32| -> [f32; 3] {
        if xx < 0 || yy < 0 || xx >= w as i32 || yy >= h as i32 {
            [0.0; 3]
        } else {
            let p = img.get_pixel(xx as u32, yy as u32);
            [p[0] as f32, p[1] as f32, p[2] as f32]
        }
    };
    let p00 = get(x0, y0);
    let p10 = get(x0 + 1, y0);
    let p01 = get(x0, y0 + 1);
    let p11 = get(x0 + 1, y0 + 1);
    let mut out = [0f32; 3];
    for c in 0..3 {
        out[c] = p00[c] * (1.0 - fx) * (1.0 - fy)
            + p10[c] * fx * (1.0 - fy)
            + p01[c] * (1.0 - fx) * fy
            + p11[c] * fx * fy;
    }
    out
}

/// Alinea el rostro a 112x112 con una transformación de similitud (rotación,
/// escala y traslación) calculada por mínimos cuadrados sobre los 5 puntos.
/// Devuelve píxeles RGB entrelazados en [0,255].
pub fn align_face(rgb: &RgbImage, src: &[[f32; 2]; 5]) -> Vec<f32> {
    const DST: [[f32; 2]; 5] = [
        [38.2946, 51.6963],
        [73.5318, 51.5014],
        [56.0252, 71.7366],
        [41.5493, 92.3655],
        [70.7299, 92.2041],
    ];
    let mut sm = [0f32; 2];
    let mut dm = [0f32; 2];
    for i in 0..5 {
        sm[0] += src[i][0];
        sm[1] += src[i][1];
        dm[0] += DST[i][0];
        dm[1] += DST[i][1];
    }
    for v in [&mut sm, &mut dm] {
        v[0] /= 5.0;
        v[1] /= 5.0;
    }
    let mut num_re = 0f32;
    let mut num_im = 0f32;
    let mut den = 0f32;
    for i in 0..5 {
        let px = src[i][0] - sm[0];
        let py = src[i][1] - sm[1];
        let qx = DST[i][0] - dm[0];
        let qy = DST[i][1] - dm[1];
        num_re += px * qx + py * qy;
        num_im += px * qy - py * qx;
        den += px * px + py * py;
    }
    if den < 1e-8 {
        return vec![0.0; 112 * 112 * 3];
    }
    let are = num_re / den;
    let aim = num_im / den;
    // A = [[are, -aim], [aim, are]]; t = dm - A*sm
    let tx = dm[0] - (are * sm[0] - aim * sm[1]);
    let ty = dm[1] - (aim * sm[0] + are * sm[1]);
    let det = are * are + aim * aim;
    if det < 1e-12 {
        return vec![0.0; 112 * 112 * 3];
    }
    // Inversa de A: [[are, aim], [-aim, are]] / det
    let inv = [are / det, aim / det, -aim / det, are / det];
    let mut out = vec![0f32; 112 * 112 * 3];
    for y in 0..112i32 {
        for x in 0..112i32 {
            let dx = x as f32 - tx;
            let dy = y as f32 - ty;
            let sx = inv[0] * dx + inv[1] * dy;
            let sy = inv[2] * dx + inv[3] * dy;
            let px = bilinear(rgb, sx, sy);
            let idx = ((y * 112 + x) * 3) as usize;
            out[idx] = px[0];
            out[idx + 1] = px[1];
            out[idx + 2] = px[2];
        }
    }
    out
}

/// Decodifica una imagen (JPEG/PNG/WebP) desde base64, con o sin prefijo data URL.
/// Limita el lado mayor a 1600 px para evitar abusos de memoria.
pub fn decode_image_base64(input: &str) -> AppResult<RgbImage> {
    let clean = input.trim();
    let b64 = match clean.find("base64,") {
        Some(i) => &clean[i + 7..],
        None => clean,
    };
    let bytes = STANDARD
        .decode(b64.trim())
        .map_err(|_| AppError::BadRequest("La imagen de la cámara no es base64 válido.".into()))?;
    if bytes.len() > 12 * 1024 * 1024 {
        return Err(AppError::BadRequest("La imagen excede 12 MB.".into()));
    }
    // Comprueba dimensiones antes de decodificar para evitar bombas de
    // descompresión (PNG/WebP pequeños con dimensiones enormes).
    let reader = image::ImageReader::new(std::io::Cursor::new(&bytes))
        .with_guessed_format()
        .map_err(|_| AppError::BadRequest("No se pudo leer el formato de la imagen de la cámara.".into()))?;
    let (iw, ih) = reader
        .into_dimensions()
        .map_err(|_| AppError::BadRequest("No se pudo leer la imagen de la cámara.".into()))?;
    if iw == 0 || ih == 0 || iw > 10_000 || ih > 10_000 || (iw as u64).saturating_mul(ih as u64) > 48_000_000 {
        return Err(AppError::BadRequest(
            "La imagen de la cámara tiene dimensiones demasiado grandes.".into(),
        ));
    }
    let img = image::load_from_memory(&bytes)
        .map_err(|_| AppError::BadRequest("No se pudo leer la imagen de la cámara.".into()))?;
    let rgb = img.to_rgb8();
    let (w, h) = rgb.dimensions();
    if w > 1600 || h > 1600 {
        let scale = 1600.0 / w.max(h) as f32;
        let nw = ((w as f32 * scale).round() as u32).max(1);
        let nh = ((h as f32 * scale).round() as u32).max(1);
        return Ok(image::imageops::resize(&rgb, nw, nh, FilterType::Triangle));
    }
    Ok(rgb)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cosine_and_normalize() {
        let a = normalize(&[3.0, 4.0]);
        assert!((a[0] - 0.6).abs() < 1e-6);
        assert!((cosine(&a, &a) - 1.0).abs() < 1e-6);
        assert!(cosine(&a, &normalize(&[-4.0, 3.0])).abs() < 1e-6);
    }

    #[test]
    fn alignment_identity_points_produce_nonempty_image() {
        let img = RgbImage::from_pixel(200, 200, image::Rgb([120, 130, 140]));
        let src = [[80.0, 90.0], [120.0, 90.0], [100.0, 110.0], [85.0, 130.0], [115.0, 130.0]];
        let out = align_face(&img, &src);
        assert_eq!(out.len(), 112 * 112 * 3);
        assert!(out.iter().any(|v| *v > 0.0));
    }

    #[test]
    fn nms_iou() {
        assert!((iou(0.0, 0.0, 10.0, 10.0, 0.0, 0.0, 10.0, 10.0) - 1.0).abs() < 1e-6);
        assert_eq!(iou(0.0, 0.0, 10.0, 10.0, 20.0, 20.0, 10.0, 10.0), 0.0);
    }
}
