# Avisos de terceros

Este proyecto (`toguz-engine`, GPL-3.0-only, ver [`LICENSE`](LICENSE)) no
redistribuye código de terceros en el repositorio. El único componente
externo que se usa —como ancla externa de fuerza para medir el motor por
SPRT, no como dependencia del código propio— es un motor AlphaZero clonado
aparte por quien reproduzca las mediciones, en
`third_party/alpha_zero_toguz_Qumalaq/`. Ese directorio está fuera de
control de versiones (ver `.gitignore`): no hay ficheros de terceros en
este repositorio, solo el puente que lo invoca por el protocolo TKP
(`python/alphazero-bridge/`).

## `alpha_zero_toguz_Qumalaq` (Eraly-ml)

- **Repositorio original**: [`Eraly-ml/alpha_zero_toguz_Qumalaq`](https://github.com/Eraly-ml/alpha_zero_toguz_Qumalaq).
- **Commit clonado y usado en las mediciones de este proyecto**:
  `1c4faac94d4d936dfb9b728d9c5021b50753825c` (2026-02-18).
- **Licencia**: MIT.
- **Copyright**: (c) 2023 Michael Hu.

Texto de la licencia MIT tal como aparece en el `LICENSE` de ese
repositorio:

```
MIT License

Copyright (c) 2023 Michael Hu

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

Dónde se usa en este repositorio:

- `python/alphazero-bridge/`: puente TKP (`docs/tkp-protocol.md`) que
  importa los módulos de ese clon sin modificarlos, para enfrentar el motor
  de terceros a los agentes de este proyecto en `tk-arena-cli`. Detalle en
  [`python/alphazero-bridge/README.md`](python/alphazero-bridge/README.md).
- `docs/history/fase-2.md`, `docs/external-contenders.md` y
  `experiments/ELO.md`: mediciones de Elo del motor de este proyecto contra
  ese motor externo, usado como ancla de fuerza (brief §5, criterio de
  ancla externa).

El commit y el checkpoint concretos usados en cada medición quedan
también fijados, en control de versiones, en `third_party/MANIFEST.md`.
