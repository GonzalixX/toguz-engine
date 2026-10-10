# Victoria de nuestro motor, autónomo, contra TogyzQumalaq Pro (nivel alto)

**Conclusión de una línea: una victoria, no una medición.** Nuestro motor,
jugando de forma autónoma (red `az-gen7` + libro de aperturas, 10 s por
jugada), ganó una partida contra el bot de nivel más alto anunciado de una
app comercial de Togyzqumalaq. Gonza jugó la partida real en el móvil, pero
sin decidir ninguna jugada propia: transcribía las jugadas del bot rival y
las que nuestro motor decidía automáticamente (§1). Es la primera partida
completa que este proyecto registra contra un rival externo fuerte — algo
que la Fase 6 dejó sin cerrar
(`experiments/results/manual/2026-09-18_ancla-externa-toguz-arena.md`) —,
pero sigue siendo **una sola partida, contra un rival cuya técnica no consta
públicamente**. Nada de esto sustituye una medición por pares con SPRT.

- **Fecha:** 2026-09-18
- **Partida:** `experiments/results/manual/2026-09-18_vs-togyzqumalaq-pro.tkn`
  (con su `.session.json` al lado)
- **Reglamento:** kazajo (`kazakh`), 2×9 hoyos, 162 piedras, umbral 82.
- **Resultado:** `1-0`, `Score 91:71`, `Termination threshold` (las blancas,
  jugadas por nuestro motor, llegan primero a 82 piedras en su kazán).
- **135 medias jugadas.**

## 1. Qué se jugó y cómo

Gonza jugó la partida real en la app, con blancas declaradas como su color, y
transcribía cada jugada del bot (negras) en la interfaz local del proyecto
(modo de sesión externa de `tk-play serve`, el mismo mecanismo usado en el
intento contra Toguz Arena). En ese modo, el color que Gonza declara como
propio **lo juega automáticamente nuestro propio motor**, no Gonza: está en
el código, en el doc comment de `ExternalMeta::gonza_color`
(`apps/tk-play/src/session.rs`) — «the colour Gonza plays online himself,
automatically played by our own engine» —, y lo confirma el test
`external_session_with_gonza_white_makes_the_engine_open`
(`apps/tk-play/tests/serve.rs`); el `.session.json` de esta partida registra
`"gonzaColor":"white"`. Así que fue el motor, no Gonza, quien decidió de
forma autónoma las 68 jugadas de las blancas, con la red campeona de la
Fase 5-6 (`az-gen7`) más el libro de aperturas versionado
(`data/books/kazakh-az-gen7-book-fixed.tkb`), 10 s por jugada, **sin tablas
de finales** (no están presentes en este worktree). El papel de Gonza se
limitó a transcribir en el móvil las 67 jugadas del bot de la app y a
introducir en la interfaz local las jugadas que el motor decidía; no decidió
ninguna jugada por su cuenta.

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
  *Actualización 2026-10-10:* Gonza ha revisado las apps de Togyzqumalaq de
  ambas tiendas y TogyzQumalaq Pro es la única cuyo bot tiene cuatro niveles
  de dificultad. Por eso suponemos que es la app del artículo de Zhussupova
  (§2.3), cuyo «level 4» no llegó a ganar su red. Sigue siendo una
  observación propia, no una fuente pública, y el artículo no nombra la app;
  el paper lo trata como supuesto explícito (`docs/paper/draft.md` §7.6).
- No se pudieron leer las descargas ni las reseñas de Google Play.
- **Sí se localizó un precedente público** de alguien que entrenó una
  arquitectura estilo AlphaZero para este juego y publicó un contraste de
  fuerza contra una app comercial — con salvedades importantes que lo alejan
  de ser equivalente a esto, detalladas en §2.3. De los otros proyectos
  AlphaZero públicos para Togyzqumalak que ya se habían localizado —
  <https://huggingface.co/spaces/Eraly-ml/togyz-kumalak-alphazero>,
  <https://www.levinson.ai/games/togyz-kumalak>, y Toguz Arena
  (<https://toguzkumalak.com/about>, «redes neuronales estilo AlphaZero y
  análisis clásico» sobre 18,4 millones de posiciones) — ninguno de estos
  tres publica un contraste de fuerza contra una app comercial. Otros
  proyectos abiertos sin agente medible: `github.com/yesetsissenov/togyz-kumalak`
  (HTML5, alfa-beta) y `github.com/zhasulan/gym-togyzkumalak` (entorno Gym).

En resumen: **no sabemos contra qué hemos ganado.** Ni la técnica de su IA ni
la caracterización de su nivel más alto tienen respaldo público. Esto no
descalifica el resultado — es una partida real, contra un rival real, en una
plataforma comercial identificable — pero limita lo que se puede decir de él.

### 2.3. Un precedente encontrado, verificado contra la fuente primaria

Sí hay un precedente público de alguien que entrenó una arquitectura estilo
AlphaZero para Togyzqumalak y midió su fuerza contra una app comercial:
Dinara Zhussupova, «Applying Self-Play Reinforcement Learning to Kazakh
National Board Games: A Case Study on Togyzkumalak», *Journal of Problems in
Computer Science and Information Technologies*, vol. 4, nº 2, 2026,
pp. 3-13, DOI <https://doi.org/10.26577/jpcsit4220261> (ficha del artículo:
<https://jpcsit.kaznu.kz/index.php/kaznu/article/view/198>). La autora
pertenece al Institute of Mathematics and Mathematical Modeling, en Astaná
(Kazajistán). Código: <https://github.com/zhus-dika/togyz-qumalaq-agent>.

Cita textual de la sección 6.2 (p. 12):

> «To assess how the convolutional policy – value network used with MCTS
> translates into practical playing strength, we evaluated the final
> checkpoint against The Togyz Qumalaq mobile app. The MCTS agent
> consistently defeated levels 1–3 (as Bastaushy), while level 4 remains an
> open challenge. For context, the best DQN baseline reliably beats only
> levels 1–2, reflecting the limits of a flat MLP without spatial inductive
> bias.»

Traducción: «Para evaluar cómo se traduce en fuerza de juego práctica la red
convolucional de política-valor usada con MCTS, evaluamos el punto de control
final contra la app móvil The Togyz Qumalaq. El agente MCTS venció de forma
consistente a los niveles 1-3 (jugando de Bastaushy), mientras que el nivel 4
sigue siendo un reto abierto. Como referencia, la mejor base DQN solo vence de
forma fiable a los niveles 1-2, lo que refleja los límites de un MLP plano sin
sesgo inductivo espacial.»

Su arquitectura y su cómputo: red convolucional de 30 bloques residuales, 256
canales, **41.100.362 parámetros entrenables**, `numMCTSSims = 300`, búfer de
repetición de 200.000 ejemplos, arena de promoción de 40 partidas con umbral
≥60 %, sobre la librería `suragnair/alpha-zero-general`. **172 horas** de
entrenamiento en una GeForce RTX 4060 Max-Q/Mobile, 16 GB de RAM y 8 GB de
GPU.

**Las salvedades, que son la mitad del valor de esto — ninguna se puede
omitir:**

1. **El artículo no identifica la app**, y eso no cambia: dice «The Togyz
   Qumalaq mobile app» y nada más — sin editor, sin identificador de
   paquete, sin plataforma, sin enlace de tienda. El README de su
   repositorio enlaza tres implementaciones distintas
   (<https://iggamecenter.com>, <https://playok.com> y el paquete de
   Android `kz.enu`, de la Universidad Nacional Euroasiática), y
   **ninguna** coincide con `com.togyzqumalaq.mobile`, que es la que jugó
   Gonza (§2.1). Dicho esto, **Gonza ha comprobado por su cuenta que no
   existe ninguna otra aplicación con ese nombre exacto** y, con esa
   comprobación por delante, **decide afirmar que es la misma app**. La
   cadena de evidencia completa, sin esconder nada: el artículo no aporta
   ningún identificador propio; la identificación descansa por entero en
   la comprobación de Gonza, no en una fuente publicada. Queda afirmada,
   no como duda abierta.
2. **«Bastaushy» no es un nivel de dificultad**, aunque su traducción literal
   («principiante») suene a eso. Es el término del propio juego para quien
   mueve primero — el artículo lo define en su §2.1: «Bastaushy (Beginner)»
   frente a «Kostaushy (Continuer)». Su resultado de niveles 1-3 se midió
   **jugando siempre de primeros**; no hay dato de cómo les fue de segundos.
3. **Su frase sobre el nivel 4 no trae ni una cifra.** «Remains an open
   challenge» es una línea de la discusión de resultados: no dice si pierden
   siempre, si empatan a veces o si no lo probaron a fondo. Sin tabla, sin
   número de partidas, sin tasa de victorias contra la app — a diferencia de
   los datos detallados que sí publican contra una política aleatoria.

**El contraste que sí se puede hacer, con esas tres salvedades por
delante:** su red tiene 41.100.362 parámetros y 172 horas de GPU detrás; la
nuestra tiene **129.547** — son 317 veces más parámetros — y la campaña de la
Fase 7 fueron unas horas en una GPU de la misma clase (también una RTX 4060
de portátil, coincidencia que vale la pena anotar porque hace el contraste de
cómputo más legible). En el eje que sí importa, las dos pruebas son del
mismo tipo: **un motor autónomo contra los niveles de esa app**. El suyo, con
esos 41.100.362 parámetros y 172 h de GPU, reporta el nivel 4 como «reto
abierto» (cita textual más arriba). El nuestro, con 129.547 parámetros, ganó
una partida completa al nivel 4. Es coherente con la conclusión central de la
Fase 7 — que la palanca fue la diversidad de los datos de autojuego y no el
tamaño de la red (`docs/history/fase-7.md` §Closing) — pero **no es una prueba
de ello**: son proyectos distintos, contra apps que el 2026-09-18 creíamos
distintas (desde el 2026-10-10 suponemos que es la misma, ver §2.2), con
metodologías distintas. Y, sobre todo, **no hemos jugado
contra su agente**: que nuestro motor, jugando también en solitario, lograra
lo que ellos reportan como reto abierto **no demuestra** que nuestro enfoque
sea mejor que el suyo — son pruebas independientes, contra un tercero, sin
control de condiciones, no un enfrentamiento directo entre los dos agentes.
Un lector tiene que salir de este párrafo sabiendo exactamente qué se puede y
qué no se puede concluir de él.

Dato de contexto aparte: es, hasta donde se ha localizado, el **único**
proyecto público que publica una evaluación de fuerza contra una app
comercial de este juego, aunque sea sin cifras para el nivel más alto. Eso da
la medida de lo raro que es este tipo de dato en este dominio.

## 3. Qué dice el análisis

El análisis se hizo con `tk-play analyse` sobre el `.tkn` de la partida, con
la red campeona nueva de la Fase 7 (`data/nets/kazakh/az-p7-gen6.onnx`)
a `nodes=8000` por posición, umbral de aviso de 2 piedras. Como ninguna
jugada fue decisión de Gonza (§1), esta tabla no mide obediencia humana:
mide, jugada a jugada, si el motor que jugó cada bando eligió lo mismo que
el motor que analizó después. Columna de las blancas: `az-gen7` con libro,
10 s por jugada — el motor que jugó de verdad la partida — contra
`az-p7-gen6` sin libro y con presupuesto de nodos — el motor que la analizó
después, una configuración bastante más fuerte. Columna de las negras: el
bot de la app contra ese mismo analizador. Son dos configuraciones
distintas y una es bastante más fuerte, así que que difieran en la mitad de
las jugadas de las blancas no es sorprendente ni preocupante:

| tramo | blancas: `az-gen7` (jugó) vs `az-p7-gen6` (analizó) | negras: bot de la app vs `az-p7-gen6` (analizó) |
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

Lectura honesta de la tabla, y la que sí se sostiene: **en el medio juego, el
motor que jugó (`az-gen7`, blancas) coincidió con el analizador el 60,0 % de
las veces, y el bot de la app solo el 24,0 %.** Es la comparación que
importa, porque mide a los dos jugadores con la misma vara — el analizador —
y no depende de qué decidiera Gonza, que no decidió nada (§1). Ahí, en el
medio juego, es donde más se separan los dos lados y, según esta lectura, es
donde se decidió la partida. Es una lectura de **una** partida, sobre **28**
jugadas señaladas, no una muestra de la que sacar una cifra de fuerza; y,
como las dos configuraciones que jugaron y analizaron no son la misma
(párrafo anterior), ni el 50,0 % ni el 34,3 % totales deben leerse como un
fallo de nadie.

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
   `docs/history/fase-7.md` §"The P7-SPRT protocol") — que exige cientos de
   pares antes de publicar una cifra. Una victoria es una anécdota trazable
   (partida completa, versión de app, fecha), no una estadística.
2. **No es una victoria sobre el agente de Zhussupova (2026).** Nuestro motor
   consiguió lo que ese trabajo reporta como reto abierto, y eso sí se afirma
   (§2.3) — pero las dos pruebas son independientes, contra un tercero, sin
   condiciones controladas y sin que los dos motores se hayan enfrentado
   nunca. «Logramos lo que ellos dan por no logrado» es defendible; «somos más
   fuertes que su agente» no está medido.
3. **No sabemos contra qué se ganó.** Sin la técnica de la IA rival ni su
   nivel más alto caracterizado en fuente pública alguna (§2.2), no se puede
   decir "vencimos al nivel X" con más respaldo que lo que la app afirma de
   sí misma.
4. **No es un contraste válido del valor de las tablas de finales**: que diera
   igual jugar sin ellas aquí no dice nada de posiciones donde sí importarían.

## 5. Qué haría falta para que esto demostrara algo

Varias partidas, no una; alternar colores (aquí el motor jugó siempre con
blancas, porque así lo declaró Gonza al abrir la sesión, §1); a ser posible
sin transcripción manual jugada a jugada (no se ha investigado si la app
admite algún canal programático, lo que quitaría a Gonza de en medio como
intermediario); y una captura del selector de niveles para saber con qué
nivel se jugó, no solo con qué nombre.

Además, ahora hay una comparación obvia sin hacer: esta partida se ganó con
`az-gen7`, la campeona de la Fase 6. La Fase 7 produjo `az-p7-gen6`, que le
gana a `az-gen7` por **+162,3 Elo [+144,9, +180,5]** con N fijo
(`experiments/log/2026-09-18-phase7-blockE-three-publishable-measurements.md` §"Phase 7 — Block E"). El resultado de esta partida se
consiguió con la red **antigua**; repetir el experimento con `az-p7-gen6`,
varias veces y alternando color, es el siguiente experimento obvio y es lo
que convertiría esto en una medición y no en una partida.

Nada de esto está planificado ni prometido: queda anotado como lo que haría
falta, no como trabajo comprometido.
