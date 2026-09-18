# Victoria de Gonza, asistido, contra TogyzQumalaq Pro (nivel alto)

**Conclusión de una línea: una victoria, no una medición.** Gonza ganó una
partida contra el bot de nivel más alto anunciado de una app comercial de
Togyzqumalaq, jugando él en el móvil y consultando nuestro motor como
aconsejante. Es la primera partida completa que este proyecto registra contra
un rival externo fuerte — algo que la Fase 6 dejó sin cerrar
(`experiments/results/manual/2026-09-18_ancla-externa-toguz-arena.md`) —, pero
sigue siendo **una sola partida, con asistencia parcial, contra un rival cuya
técnica no consta públicamente**. Nada de esto sustituye una medición por
pares con SPRT.

- **Fecha:** 2026-09-18
- **Partida:** `experiments/results/manual/2026-09-18_170232_vs-hard-bot_victoria contra hard bot app togyz qumalaq.tkn`
  (y su `.md`/`.session.json` al lado)
- **Reglamento:** kazajo (`kazakh`), 2×9 hoyos, 162 piedras, umbral 82.
- **Resultado:** `1-0`, `Score 91:71`, `Termination threshold` (blancas —
  Gonza — llegan primero a 82 piedras en su kazán).
- **135 medias jugadas.**

## 1. Qué se jugó y cómo

Gonza jugó la partida real en la app, con blancas, y transcribía cada jugada
del bot (negras) en la interfaz local del proyecto (modo de sesión externa de
`tk-play serve`, el mismo mecanismo usado en el intento contra Toguz Arena).
El motor devolvía su recomendación con la red campeona de la Fase 5-6
(`az-gen7`) más el libro de aperturas versionado
(`data/books/kazakh-az-gen7-book-fixed.tkb`), 10 s por jugada, **sin tablas de
finales** (no están presentes en este worktree). Gonza decidía cada jugada por
su cuenta, siguiera o no la recomendación.

**Hubo un intento previo el mismo día, y lo cortó un defecto nuestro.** La
partida
`experiments/results/manual/2026-09-18_152116_vs-hard-bot_hard bot app Togyz Qumalaq.tkn`
quedó registrada como `Result 0-1`, `Termination timeout` en la semijugada 34,
con Gonza ganando 44-33. No fue una derrota por juego ni se le acabó a él
ningún reloj: `tk-play serve` daba la partida por perdida cuando **nuestro
propio motor** superaba su presupuesto por jugada, y el motor lo superó porque
la máquina estaba saturada por la campaña de autojuego del Bloque D de esta
misma fase, con nueve a doce hilos ocupados. Es decir: el experimento de la
fase tumbó la partida del experimento externo.

La regla venía de `tk-arena`, donde es correcta —allí se mide una competición
y un motor que revienta su control ha perdido—, pero en un tablero local para
analizar no protege nada. Corregido el mismo día (`fix(ui): que el motor vaya
lento ya no te cuesta la partida`): un desbordamiento de presupuesto ya no
termina la partida, y sólo un reloj configurado a propósito puede hacerlo. Se
deja anotado aquí porque el fichero de aquella partida seguirá diciendo
`timeout` para siempre y conviene que quien lo lea sepa que ese token describe
un fallo de la herramienta, no el juego.

La partida documentada aquí es el segundo intento, jugado hasta el final.

## 2. Contra qué se jugó

### 2.1. Lo verificado

La app es **TogyzQumalaq Pro**, del editor **Temir Dyussebayev**. El sitio
oficial es <https://togyzkumalak.kz/en/>, que enlaza como suyas tanto la ficha
de Android (<https://play.google.com/store/apps/details?id=com.togyzqumalaq.mobile>,
paquete `com.togyzqumalaq.mobile`) como la de iOS
(<https://apps.apple.com/kz/app/togyzqumalaq-pro/id6768343610>, versión
1.1.39). La valoración de iOS es 5,0 sobre **solo 13 valoraciones**: una
muestra que no sostiene nada por sí sola. Cuidado con no confundirla con otra
app distinta, **«TogyzQumalaq Online»** (`id6444885752`, desarrollador Talgat
Sabyrov), que no es ésta.

### 2.2. Lo no verificado

- **Qué técnica usa su IA: no consta.** Ni la web oficial, ni la ficha de
  tienda, ni notas de versión dicen nada concreto. La web solo promete «de
  principiante a maestro» (kazajo: «жаңадан бастап шеберге дейін»).
- **El número de niveles y el nombre del más alto no están confirmados por
  ninguna fuente pública.** Que sean cuatro niveles y que el más alto se llame
  «difícil» es lo que dice Gonza desde la app, no algo documentado fuera de
  ella. Queda pendiente una captura del selector de niveles.
- No se pudieron leer las descargas ni las reseñas de Google Play.
- **No se localizó ningún precedente público** de alguien que hubiera
  entrenado una arquitectura estilo AlphaZero para este juego y documentara no
  poder ganar a esta app en concreto (búsqueda en inglés, ruso y kazajo, en
  GitHub, Reddit y Hacker News). Existen proyectos AlphaZero públicos para
  Togyzqumalak — <https://huggingface.co/spaces/Eraly-ml/togyz-kumalak-alphazero>,
  <https://www.levinson.ai/games/togyz-kumalak>, y Toguz Arena
  (<https://toguzkumalak.com/about>, «redes neuronales estilo AlphaZero y
  análisis clásico» sobre 18,4 millones de posiciones) — pero ninguno publica
  un contraste de fuerza contra una app comercial. Otros proyectos abiertos
  sin agente medible: `github.com/yesetsissenov/togyz-kumalak` (HTML5,
  alfa-beta) y `github.com/zhasulan/gym-togyzkumalak` (entorno Gym).

En resumen: **no sabemos contra qué hemos ganado.** Ni la técnica de su IA ni
la caracterización de su nivel más alto tienen respaldo público. Esto no
descalifica el resultado — es una partida real, contra un rival real, en una
plataforma comercial identificable — pero limita lo que se puede decir de él.

## 3. Qué dice el análisis

El análisis se hizo con `tk-play analyse` sobre el `.tkn` de la partida, con
la red campeona nueva de la Fase 7 (`experiments/nets/kazakh/az-p7-gen6.onnx`)
a `nodes=8000` por posición, umbral de aviso de 2 piedras. Mide si cada jugada
realmente jugada coincidió con la que el motor prefería en ese momento:

| tramo | Gonza (blancas) | hard bot (negras) |
| --- | --- | --- |
| apertura (ply 1-30) | 66,7 % (10/15) | 46,7 % (7/15) |
| medio juego (31-80) | 60,0 % (15/25) | 24,0 % (6/25) |
| final (81-135) | 32,1 % (9/28) | 37,0 % (10/27) |
| **total** | **50,0 % (34/68)** | **34,3 % (23/67)** |

28 de las 135 jugadas quedaron señaladas para revisar (diferencia de valor por
encima del umbral). La evaluación desde blancas era +48,5 tras la primera
jugada, +133 en el ply 10, +159 en el ply 30, y **satura** (|valor| ≥ 161)
desde el ply 63 en adelante — el 44 % de la partida con el resultado, según
el motor, prácticamente decidido.

**Aviso imprescindible sobre esos valores.** Desde la Fase 5, la cabeza de
valor de `az` aprende el **resultado** de la partida (victoria/derrota), no un
margen en piedras (ADR 0016 D2, addendum «Pasos 6 y 7»). Un valor de ±162
significa «resultado prácticamente seguro según la red», **no** «162 piedras
de ventaja» — el número invita a leerse como piedras y no lo es. Lo mismo
aplica a los +48,5/+133/+159 intermedios: misma escala de certeza, no piedras.

Lectura honesta de la tabla: Gonza siguió al motor en la mitad de sus
jugadas, más en el medio juego (60 %) que en la apertura o el final. El bot
siguió al motor todavía menos (34,3 % en total), sobre todo en el medio juego
(24,0 %). Coherente con una partida donde Gonza jugó bien con ayuda parcial y
el bot se apartó más del juego que el motor consideraba fuerte — pero es una
lectura de **una** partida, sobre **28** jugadas señaladas, no una muestra de
la que sacar una cifra de fuerza.

### Sobre jugar sin tablas de finales

La partida se jugó sin `TbPath` cargado. El análisis sugiere que no importó
en este caso concreto: el valor ya estaba saturado desde el ply 63, mucho
antes de llegar a los finales de pocas piedras que cubren las tablas
generadas (`kazakh` `s = 0..7`, cierre de la Fase 6 en `CLAUDE.md`). Esto es
una **observación de una partida**, no una conclusión sobre el valor de las
tablas de finales en general: en una posición reñida hasta el final, su
ausencia sí podría costar precisión.

## 4. Qué NO demuestra esto

1. **No es una medición de fuerza.** No hay Elo ni intervalo de confianza; el
   propio proyecto tiene un protocolo para eso — P7-SPRT (ADR 0019,
   `docs/plans/fase-7.md` §"El protocolo P7-SPRT") — que exige cientos de
   pares antes de publicar una cifra. Una victoria es una anécdota trazable
   (partida completa, versión de app, fecha), no una estadística.
2. **No es «nuestro motor ganó a la app».** Fue Gonza, jugando él mismo, que
   siguió la recomendación del motor en el 50 % de sus jugadas y decidió por
   su cuenta en la otra mitad.
3. **No sabemos contra qué se ganó.** Sin la técnica de la IA rival ni su
   nivel más alto caracterizado en fuente pública alguna (§2.2), no se puede
   decir "vencimos al nivel X" con más respaldo que lo que la app afirma de
   sí misma.
4. **No es un contraste válido del valor de las tablas de finales**: que diera
   igual jugar sin ellas aquí no dice nada de posiciones donde sí importarían.

## 5. Qué haría falta para que esto demostrara algo

Varias partidas, no una; alternar colores (aquí Gonza jugó siempre con
blancas); partidas con y sin asistencia, para separar la fuerza del motor de
la de Gonza ayudado; a ser posible el motor jugando solo, sin transcripción
manual jugada a jugada (no se ha investigado si la app admite algún canal
programático); y una captura del selector de niveles para saber con qué nivel
se jugó, no solo con qué nombre. Nada de esto está planificado ni prometido:
queda anotado como lo que haría falta, no como trabajo comprometido.
