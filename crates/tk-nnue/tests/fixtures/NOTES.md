# Fixtures de correspondencia (Fase 4, Paso 4, ADR 0015 D3)

Generados una vez por `python/nnue` a partir del checkpoint real de Bestemshi
(`experiments/nets/bestemshi/nnue-v1.pt`, primera ronda de entrenamiento,
Paso 3). Son una foto fija: no se regeneran al reentrenar la red de
producción — su único propósito es fijar una regresión permanente de "la
inferencia entera en Rust reproduce la inferencia en floats de PyTorch
dentro de una tolerancia", independiente de lo buena que sea la red del
momento.

- `reference.safetensors`: los pesos reales (`fc1..fc4.{weight,bias}`,
  metadata `input_len=237`, `hidden=512,32,32`, `ruleset_tag=3` = Bestemshi),
  formato descrito en `docs/adr/0015-nnue.md` D4.
- `reference_cases.bin`: 300 casos reales, cada uno `952` bytes: `237`
  valores `f32` little-endian (un vector de entrada ya codificado,
  `tk_nnue::encoding::encode`, tomado de posiciones reales de autojuego de
  `experiments/datasets/bestemshi/selfplay-v1.tkds`) seguido de `4` bytes
  `f32` little-endian (la salida en punto flotante de `reference.safetensors`
  sobre ese vector, calculada por PyTorch). Generado por
  `python/nnue/dump_reference_fixture.py`.
