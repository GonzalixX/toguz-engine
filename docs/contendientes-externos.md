# Contendientes externos: contra qué se puede medir este motor

El brief §5 exige ganar a un ancla externa a igualdad de tiempo, y §7.5 pide
además contrastar contra jugadores humanos. El ancla en uso desde la Fase 2
(`third_party/alpha_zero_toguz_Qumalaq`, vía `python/alphazero-bridge/`) se ha
quedado sin capacidad de discriminar: en el duelo de la red campeona de la
Fase 5 perdió **46 de 48 partidas** (`experiments/ELO.md` §"Motor externo
`alpha_zero_toguz_Qumalaq`"). Este documento inventaria qué más existe hoy en
el mundo y cuál de ello sirve para medir. Investigado el 2026-09-18, en
español, inglés, ruso, kazajo y kirguís.

**Este documento no propone ninguna decisión ni toca código.** Es el material
sobre el que Gonza decide si merece la pena montar un ancla nueva, y cuál.
Mismo criterio que `experiments/results/manual/adquisicion-datos-humanos.md`:
"no lo dice" y "no lo he podido leer" son respuestas distintas, y las dos
aparecen abajo tal cual.

## Resumen

1. ~~No existe ningún rival de código abierto más fuerte que el ancla
   actual.~~ **Matizado el 2026-09-19: ya no es del todo cierto.** Apareció
   un candidato de código abierto con fuerza demostrada contra terceros
   (Zhussupova 2026), aunque no se sabe si publica pesos entrenados ni si es
   automatizable hoy. Sigue siendo cierto que, en GitHub, en literatura
   académica y en motores genéricos, no había nada con pesos entrenados y
   fuerza demostrable hasta esta fecha. Ver apartado 8.1.
2. **Fairy-Stockfish sigue sin implementar el juego, ahora con doble
   verificación.** Ni el upstream oficial ni el fork de Mind Sports Games. La
   decisión de la Fase 2 (ADR 0013) queda reforzada, no desmentida.
3. **Las IAs que sí han demostrado fuerza contra humanos fuertes son cerradas
   e inaccesibles.** Ninguna publica Elo, partidas, binario ni API. No hay
   nada contra lo que automatizar un SPRT.
4. **Toda la evidencia objetiva de fuerza del estado del arte cabe en dos
   marcadores**: 6 puntos en un campeonato de programas de 2014 o 2015, y un
   2:0 contra dos maestras internacionales en agosto de 2025. Nada más está
   medido; el resto es prensa generalista.
5. **A falta de fuente que lo contradiga, `tk-tablebase` es la única tabla de
   finales documentada que existe para esta familia de juegos.**
6. **Actualización 2026-09-19: ya hay una victoria verificada contra un
   rival externo fuerte, pero manual, no automatizable.** El motor ganó una
   partida completa al bot de nivel más alto de la app comercial
   TogyzQumalaq Pro. No sustituye a un ancla con SPRT: es una partida suelta,
   sin Elo ni intervalo. Ver apartado 8.2.

## 1. Lo que es automatizable hoy

| Candidato | Vía de automatización | Fuerza | Para qué sirve |
| --- | --- | --- | --- |
| `alpha_zero_toguz_Qumalaq` | puente TKP ya escrito | agotada (2/48) | ancla histórica, ya no discrimina |
| Ludii | API Java headless | sin medir, previsiblemente baja | suelo de "IA general sin dominio" + tercera fuente de reglas |
| playstrategy.org | Bot API HTTP (OAuth), puente propio (`python/playstrategy-bot/`, ADR 0020) | bots oficiales voraces, 1114-1839 Elo interno | partidas contra humanos, no techo de fuerza |

### Ludii — la segunda ancla de mejor relación coste/valor

Ludii (Digital Ludeme Project) **sí tiene el juego**, contra lo que sugería una
primera búsqueda: `https://ludii.games/details.php?keyword=Toguz+Kumalak`
describe el tablero 2x9 con dos kazanes, la captura por paridad y la regla de
un solo tuzdyk por partida, y ofrece el fichero `Toguz Kumalak.lud`.
Verificado de primera mano al redactar este documento.

Trae agentes genéricos de código abierto y con artículo publicado: MCTS/UCT
(con variante PUCT) y alfa-beta con profundización iterativa, ejecutables
desde su API Java en modo headless (`https://github.com/Ludeme/LudiiAI`,
`https://arxiv.org/pdf/1907.00246`), y tiene competición anual propia
(`https://github.com/Ludeme/LudiiAICompetition`).

No se espera que gane: son agentes sin conocimiento de dominio ni red
entrenada. Su valor es otro y es doble — **suelo honesto de "IA general sin
especializar"**, que permite cuantificar cuánto aporta la especialización de
este proyecto, y **cuarta implementación independiente del reglamento** para
contrastar reglas. Coste: un puente análogo al de `alphazero-bridge`.

No hay ninguna medida de fuerza publicada del agente de Ludii jugando a este
juego en concreto.

### playstrategy.org — infraestructura sí, fuerza no

Fork abierto de Lichess (AGPL) de Mind Sports Games, con Togyzqumalaq como
variante nativa de la familia Mancala. Es **la plataforma más automatizable de
todas** —Bot API documentada (`https://playstrategy.org/api`) y puente Python
`Mind-Sports-Games/playstrategy-bot`, fork de `lichess-bot`— y sus términos
permiten explícitamente cuentas de motor etiquetadas como "Bot".

Pero su IA es deliberadamente débil. El único bot que acepta togyzkumalak es
**`PS-Greedy-Four-Move`**, heurística voraz a cuatro jugadas
(`https://playstrategy.org/player/bots`). Los "Stockfish niveles 1-8" de la
misma lista son exclusivamente de ajedrez. Un hilo de su foro dice que el
jugador medio no le gana en Togyzqumalaq, lo cual dice más sobre lo fuerte que
es la captura voraz en mancala frente a aficionados que sobre su nivel frente
a un motor de verdad.

No verificado: que los endpoints `/api/bot/*` acepten de hecho el parámetro de
variante `togyzkumalak` (el YAML completo de la API no se pudo leer). El
`strategies.py` del puente solo trae estrategias de ejemplo triviales
(`RandomMove`, `Alphabetical`, `FirstMove`): la inteligencia la aporta quien
conecta su motor.

Utilidad real para este proyecto: canal para jugar partidas públicas contra
humanos (brief §7.5) y tercera fuente de reglamento — su implementación de las
reglas está escrita a mano en Scala en `Mind-Sports-Games/strategygames`.

### Addendum (2026-09-19) — verificado en producción, puente propio escrito

Lo que arriba estaba marcado "no verificado" ya no lo está: la Bot API sí
acepta la variante `togyzkumalak` (comprobado con partidas reales de la Bot
API, no solo lectura de spec) y sus reglas son equivalentes al reglamento
`kazakh` salvo el tope de 500 medias jugadas de `tk-core`, que PlayStrategy
no tiene. Detalle completo, con las dos partidas de referencia usadas para
verificarlo, en `docs/adr/0020-bot-de-playstrategy.md`.

Bots disponibles en Togyzqumalaq y su rating a fecha de esta nota:

| Bot | Rating | Acepta retos |
| --- | --- | --- |
| `PS-Greedy-Two-Move` | 1839 | sí |
| `PS-Greedy-Four-Move` | 1704 | sí |
| `PS-Greedy-One-Move` | 1114 | sí |
| `PST-Greedy-Tom` | 1606 | no (relleno de torneos) |

Actividad humana medida el 2026-09-19: más de 200 jugadores con rating,
~100 activos al mes, 10-15 partidas/día casi todo blitz 5+2 valorado, el
top histórico (>2000) inactivo desde hace meses, y un jugador fuerte activo
a diario, `mbappe29` (~1936).

Puente propio construido en `python/playstrategy-bot/` (ADR 0020): acepta
retos entrantes con `tk-engine` de motor, y opcionalmente reta a humanos
conectados cuando está libre. Cuenta BOT del proyecto: `Priapo`.

## 2. Fairy-Stockfish: doblemente descartado

- **Upstream oficial**: se leyó el `variants.ini` completo de `master`
  (`https://raw.githubusercontent.com/fairy-stockfish/Fairy-Stockfish/master/src/variants.ini`).
  Ninguna cadena `togyzkumalak`, `toguz`, `korgool`, `qumalaq` ni `mancala`.
- **Fork de Mind Sports Games**: `Fairy-Stockfish-Lib` (y sus bindings Rust y
  Java) solo expone la API de Fairy-Stockfish a otros lenguajes. Su `src/`
  contiene `fairystockfish.cpp`, `fairystockfish.h` y `tabulate.hpp`; no añade
  `variants.ini` propio ni mancala. Las reglas de Togyzqumalaq de playstrategy
  **no pasan por Fairy-Stockfish**: están en el motor de reglas Scala
  `strategygames`.

Se investigó expresamente la hipótesis de que algún fork sí lo implementara.
Queda desmentida. La conclusión de ADR 0013 se mantiene.

## 3. Lo que tiene fuerza demostrada pero no es medible

### 3.1 El campeonato mundial de programas (Pardubice)

Existe, y es el único torneo de *programas* documentado para este juego.

- **III World Championship in togyzkumalak computer programs**, Pardubice,
  organizado por la Federación Mundial y la federación checa. Ganó el equipo
  kazajo de Pavlodar **Yernar Shambayev, Diana Kenina y Serik Aktayev** con
  **6 puntos**; segundo un programa kirguís, tercero uno checo
  (`https://azh.kz/en/news/view/6748`, `https://forbes.kz/news/newsid_92105`).
- **Discrepancia de fecha sin resolver.** Las dos fuentes de prensa, publicadas
  el 20-jul-2015, sitúan el torneo el **17-19 de julio de 2015**. La Wikipedia
  en ruso sitúa la categoría de programas de ordenador en el evento de **2014**,
  con el mismo podio por países. No hay tercera fuente primaria para decidir.
  Se registra como dato con incertidumbre de un año.
- **No se encontró ninguna edición IV, V ni VI** pese a búsquedas dirigidas de
  2016 a 2023. La serie de campeonatos *humanos* sí continúa (la VII fue en
  Ankara, 9-16 de noviembre de 2024), y el Mancala Games Festival de Pardubice
  sigue vivo cada año dentro del Czech Open (el 16.º en 2025; el de 2026 está
  programado del 16 de julio al 2 de agosto, con categoría Mancala). Pero
  **ninguna fuente reciente menciona la categoría de programas**, y las páginas
  de resultados del Czech Open no se pudieron leer (los PDF devuelven 404 y
  `old.czechopen.net` tiene el certificado TLS roto). No se puede ni confirmar
  ni descartar que la categoría siga existiendo.
- **Reglamento del torneo: sin evidencia.** Ninguna fuente publica control de
  tiempo, número de partidas ni qué variante se jugó.
- **Contacto si se quisiera preguntar**: AVE CHESS z.s., organizador del Czech
  Open — `office@avechess.cz` (`https://www.czechopen.net/en/mancala/`).

### 3.2 Toguz Kumalak Master / Master Pro — el programa campeón, cerrado

**Decidido (2026-09-18): es contra este contra el que nos vamos a medir**, a
mano, con Gonza haciendo de capa de transporte entre `tk-play` y la app.
Protocolo, verificación previa de reglamento y resultados en
`experiments/results/manual/master-pro-protocolo.md`.

El autor ganador sigue activo comercialmente. Publica bajo `com.yernar.*` en
Google Play: `mastertk` y `master2` (Toguz Kumalak Master y Master Pro, con
niveles beginner→expert, análisis de posición, libro de aperturas y base de
partidas), `opentk` (aperturas), `togfind2` (puzles tácticos), `ratings`,
`toguzpod` y **`bestemsh`, una app para jugar Bestemshi contra el ordenador**
— curiosidad directamente relacionada con la Fase 3, aunque cerrada y por
tanto inútil para contrastar cifras.

Lo que **no** hay:

- **Ninguna descripción del algoritmo**, en ningún sitio. Los dos repos
  públicos del autor (`yernarsha/togyz_js`, `yernarsha/togyz_py`) son solo
  motor de reglas: se leyó `togyz.js` en crudo y no contiene minimax,
  alfa-beta, negamax ni función de evaluación, solo `init_board()`,
  `make_move()` y `check_position()`. La IA de torneo es propietaria.
- **Ninguna versión iOS** de la que haya evidencia (solo Android).
- **Ningún APK de fuente oficial**: los que circulan son mirrors de terceros.
- **Ningún dato de descargas fiable**: Google Play bloqueó la lectura
  automatizada y los agregadores dan cifras contradictorias entre sí
  (50.000+ instalaciones, y valoraciones de 2,0 / 3,0 / 4,0 según el sitio).
  Ninguna se da por buena; hace falta abrir la ficha a mano.
- **Ningún contacto**: la web personal del autor (`steveking.ru`) no resuelve.

### 3.3 La IA de Abylai Nurske — el mejor resultado contra humanos que existe

**Es el dato más fuerte de todo el inventario**, y aun así es frágil.

- **Astaná, 7-8 de agosto de 2025**, Academia de Cultura Física y Deporte, por
  el 180.º aniversario de Abai. Los campeones del mundo **Asylkhan Kozhanasip**
  y **Ayana Isahan**, ambos Maestros Internacionales de Deporte, perdieron
  **2:0** contra la IA, una partida clásica cada uno. Reportado por tres medios
  independientes (`https://rus.azattyq-ruhy.kz/news/91325-...`,
  `https://informburo.kz/kaz/newskaz/togyzqumalaqtan-...`). El presidente de la
  Federación Mundial, Alihan Baimenov, lo comparó con Kaspárov en 1997.
- **Son dos partidas.** No hay control de tiempo publicado, ni notación, ni
  Elo, ni arquitectura más allá de "aprende las reglas y responde
  dinámicamente".
- **Kyzylorda, 5-6 de marzo de 2026**, torneo internacional "Champion". El
  artículo que lo anunciaba (`https://astanatimes.com/2026/03/...`) es
  **previo al evento**: describe la IA como "equivalent to international master
  of sports" pero no da resultados. No se encontró cobertura posterior con el
  marcador real.
- **20 de marzo de 2026** (`https://24.kz/kz/.../759741-...`): el entrenador
  estatal Daulet Abdikarimov afirma que "la IA hasta hoy no ha sido derrotada
  por ningún jugador humano". El artículo añade que el sistema corre **en PC**,
  sin app, con planes de llevarlo a móvil, y que el invento fue "protegido por
  el Ministerio de Inteligencia Artificial y Desarrollo Digital" (ministerio
  real, creado el 18-9-2025) — lo que parece registro de propiedad intelectual,
  no auditoría técnica.
- **Sin nombre público, sin web, sin app, sin repositorio, sin contacto
  verificado.** No hay forma de jugar contra este sistema ni de replicar el
  experimento.

### 3.4 Las otras tres iniciativas kazajas de 2026

Las tres se desinflan al leer la fuente original, y ninguna es medible:

- **App de Almaty** (Nurlykhan Kalzhanov, `almaty.tv`, 11-2-2026). El titular
  dice "nivel de gran maestro"; el cuerpo dice que la probó **Ayazhan
  Isabayeva, estudiante de 8.º curso, candidata a maestra de deporte** — nivel
  júnior, muy por debajo de maestro internacional. Un mes de desarrollo, cifras
  internas inconsistentes (entre "10.000 partidas" y "decenas de miles de
  algoritmos"), y los propios desarrolladores proponen "competiciones robot
  contra robot" como trabajo futuro: **ni ellos tienen una medida de fuerza**.
  Sin nombre de app, sin ficha en ninguna tienda.
- **kumalak.pro** (Alihan Zhumashev, Nazarbayev Intellectual School
  Astaná-Nura, `tv7.kz`): proyecto de instituto. **El dominio no resuelve** a
  fecha de 2026-09-18.
- **"Plataforma digital"** presentada por Akim Tursyn, presidente de la
  Federación Republicana (`astanatv.kz`, 10-2-2026), sin nombre de plataforma
  ni de desarrollador. Misma fecha y ciudad que la app de Almaty:
  probablemente el mismo evento cubierto por dos medios, sin confirmar.

## 4. Descartados con evidencia de ausencia

- **Board Game Arena**: tiene Kalah y Bao la Kiswahili, **no** togyzkumalak.
- **PlayOK** (`playok.com/en/togyzkumalak/`): solo humano contra humano; no se
  encontró modo contra el ordenador para esta variante.
- **gym-togyzkumalak** (`zhasulan/gym-togyzkumalak`, MIT): entorno Gym, es
  decir un motor de reglas para que terceros entrenen. **No incluye ningún
  agente entrenado ni pesos.** Interés colateral: su codificación de estado de
  128 dimensiones, inspirada en TD-Gammon, es una alternativa contra la que
  contrastar la nuestra de 237 valores (`docs/nnue-encoding.md`).
- **Repos hobby con IA voraz**: `Naharul98/Toguz-Korgol`,
  `danilo-archive/toguz-korgol-java`. Valor cero como rival.
- **Tesis de grado de Nazarbayev University (2024)**, "Creation of a Mobile
  App: Kazakh National Game - Togyz Qumalaq": menciona aprendizaje por refuerzo
  y tres niveles de dificultad, sin algoritmo, sin Elo, sin código.
- **App Store `id=1397053103`** ("ToguzKorgool"): `itunes.apple.com/lookup`
  devuelve `resultCount: 0`. La app ya no existe.
- **Zillions of Games**: no se encontró ningún ZRF de este juego. Ausencia de
  evidencia, no evidencia de ausencia.

## 5. ¿Está el juego resuelto?

No hay evidencia de ningún trabajo publicado de análisis retrógrado ni de
tablas de finales para togyzkumalak / toguz korgool fuera de este proyecto.
Las búsquedas de "retrograde analysis" + togyzkumalak solo devuelven
bibliografía general de la técnica aplicada a otros juegos. **A falta de una
fuente que lo contradiga, `crates/tk-tablebase` (Bestemshi resuelto, Fase 3)
es la única tabla de finales documentada para esta familia de juegos.**

## 6. Advertencia práctica: cuatro apps con el mismo nombre

Hay al menos cuatro apps con nombres casi idénticos, presumiblemente con
fuerzas muy distintas: "TogyzQumalaq Pro" (Temir Dyussebayev,
`com.prodeploy.togyzqumalaq`), "ToqyzQumalaq" (Zhanat Nurbekova,
`com.enu.TogyzQumalaq`), "TogyzQumalaq Online" (Talgat Sabyrov, iOS
`id6444885752`) y la de `togyzkumalak.kz`. Para identificar cualquiera de
ellas hace falta **el nombre del desarrollador** de su ficha, no el título.

## 7. Lo que no se ha podido verificar

- **igGameCenter** (`iggamecenter.com`): 403 consistente en todos los intentos,
  con todas las rutas e idiomas. Un snippet de búsqueda menciona un "igBot" y
  un filtro de sala con "all games playable against igBot", pero **no se ha
  podido confirmar si togyzkumalak está en esa lista ni con qué fuerza**.
  Requiere abrirlo a mano en un navegador.
- **Paper de KazNU** sobre autojuego para togyzkumalak, en el *Journal of
  Problems in Computer Science and Information Technologies*
  (`https://jpcsit.kaznu.kz/index.php/kaznu/article/download/230/82`): el
  resumen indexado cita AlphaZero y afirma "nivel competitivo", pero no se pudo
  abrir el PDF. **Título, autores, año y cualquier cifra de fuerza siguen sin
  verificar.**
- **Resultados del Czech Open / Mancala Games Festival** de 2024-2026: PDF con
  404 y certificado TLS roto en el sitio antiguo.
- **Fichas de Google Play** de las apps del campeón: bloqueo de lectura
  automatizada.
- **Resultado real del torneo de Kyzylorda** del 6 de marzo de 2026.

## 8. Actualización 2026-09-19

El cuerpo de este documento es la foto del 2026-09-18. Dos hallazgos del día
siguiente lo dejan desactualizado en dos puntos concretos del resumen
(corregidos arriba, apartados 1 y 6). Este apartado no reescribe lo anterior,
lo complementa, igual que un addendum de ADR.

### 8.1 Un rival de código abierto con fuerza demostrada: Zhussupova (2026)

El 2026-09-19 se localizó y verificó un candidato que, en parte, contradice
el punto 1 del resumen original.

- **Cita**: Dinara Zhussupova (2026), «Applying Self-Play Reinforcement
  Learning to Kazakh National Board Games: A Case Study on Togyzkumalak»,
  *Journal of Problems in Computer Science and Information Technologies*,
  vol. 4, nº 2, pp. 3-13. DOI `https://doi.org/10.26577/jpcsit4220261`.
  Ficha: `https://jpcsit.kaznu.kz/index.php/kaznu/article/view/198`. Autora
  del Institute of Mathematics and Mathematical Modeling, Astaná.
- **Código abierto**: `https://github.com/zhus-dika/togyz-qumalaq-agent`.
- **Arquitectura**: AlphaZero sobre la librería
  `suragnair/alpha-zero-general`; red convolucional de 30 bloques
  residuales y 256 canales, **41.100.362 parámetros entrenables**,
  `numMCTSSims = 300`, búfer de repetición de 200.000 ejemplos, arena de
  promoción de 40 partidas con umbral ≥60 %. **172 horas** de entrenamiento
  en una GeForce RTX 4060 Max-Q/Mobile.
- **Fuerza demostrada**, cita textual del PDF (sección 6.2): «The MCTS agent
  consistently defeated levels 1–3 (as Bastaushy), while level 4 remains an
  open challenge. For context, the best DQN baseline reliably beats only
  levels 1–2, reflecting the limits of a flat MLP without spatial inductive
  bias.» Traducido: «El agente MCTS derrotó de forma consistente a los
  niveles 1-3 (jugando como Bastaushy), mientras que el nivel 4 sigue siendo
  un reto abierto. Como referencia, la mejor línea base DQN solo vence de
  forma fiable a los niveles 1-2, lo que refleja los límites de un MLP plano
  sin sesgo inductivo espacial.»

Lo que **no** se ha podido comprobar, con la misma franqueza que el resto de
este documento:

- **Si el repositorio publica pesos entrenados utilizables**, o solo el
  código de entrenamiento. No verificado. Sin pesos, no es automatizable
  como ancla aunque el código esté completo.
- **Si tiene, o se le puede poner, una interfaz tipo TKP** para enchufarlo a
  `tk-arena-cli`. No investigado.
- **Contra qué midió exactamente.** El artículo no identifica la app: dice
  «The Togyz Qumalaq mobile app» y nada más. Tampoco da niveles de
  dificultad propios, solo los de esa app de terceros.
- **Solo probaron jugando de primeros** («as Bastaushy» es el rol de quien
  abre la partida, no un nivel de dificultad).
- **Su afirmación de fuerza no trae ni una cifra**: ni número de partidas
  jugadas contra cada nivel, ni tasa de victorias, ni control de tiempo.

**Evaluación como candidato a ancla, con el mismo criterio que la sección 1
de este documento** (¿automatizable?, ¿fuerza medible?, ¿para qué serviría?):
es el **primer rival de código abierto con fuerza demostrada contra un
tercero** que aparece en todo este inventario — supera holgadamente a Ludii
(sin fuerza medida) y a `alpha_zero_toguz_Qumalaq` (agotado, 2/48). Pero
mientras no se sepa si publica pesos y cómo se le habla, **no es
automatizable hoy** y no entra en la tabla de la sección 1. Si se confirmara
que publica pesos, el trabajo pendiente sería exactamente el mismo patrón
que Ludii: escribir un puente hacia `tk-arena-cli` (o adaptar el suyo, si
`alpha-zero-general` ya expone algo reutilizable) y medir por SPRT antes de
prometer nada sobre su fuerza real.

### 8.2 Ancla externa nueva: ganada, pero no automatizable

La Fase 6 cerró su criterio de ancla externa manual **sin cumplir**
(`experiments/results/manual/2026-09-18_ancla-externa-toguz-arena.md`). El
2026-09-18, jugando de forma autónoma con la red `az-gen7` y el libro
versionado, el motor ganó una partida completa al bot de nivel más alto de
la app comercial **TogyzQumalaq Pro** (`com.togyzqumalaq.mobile`, editor
Temir Dyussebayev, también en iOS). Notación y detalle completos en
`experiments/results/manual/2026-09-18_victoria-vs-togyzqumalaq-pro.md`.

Valorado con las dos caras, igual que el resto de candidatos de este
documento:

- **A favor**: es un rival fuerte de verdad — más fuerte, por lo que se
  puede juzgar, que el techo del trabajo académico del apartado 8.1, que no
  pasa de su nivel 3 — y está disponible para cualquiera por unos euros, sin
  necesidad de contactar a nadie ni conseguir acceso especial.
- **En contra**: **no es automatizable**. Cada partida exige que una
  persona transcriba jugada a jugada entre la app y el motor, así que no se
  puede montar un SPRT de cientos de pares con esto. Sirve para partidas
  sueltas verificables — exactamente el mismo tipo de evidencia que el 2:0
  de la IA de Abylai Nurske en la sección 3.3, o el candidato del apartado
  8.1 antes de que alguien mida su fuerza con cifras — no para estimar Elo
  con intervalo de confianza.

No cambia la tabla de la sección 1 (sigue siendo la lista de lo
automatizable), pero sí cambia el balance del documento: a fecha de
2026-09-19, el proyecto ya tiene al menos una victoria verificada contra un
rival externo comercial de fuerza no trivial, algo que no existía cuando se
escribió el cuerpo de este documento el día anterior.
