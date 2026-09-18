# Protocolo: medirse contra Toguz Kumalak Master Pro a mano

Master Pro es el programa del equipo que ganó el Campeonato Mundial de
programas de togyzkumalak (`docs/contendientes-externos.md` §3.1 y §3.2). Es
app Android cerrada: sin API, sin protocolo, sin binario de torneo. La única
forma de medirse contra él es **que Gonza haga de capa de transporte**: teclea
en `tk-play` las jugadas que hace la app, y copia en la app las que responde
nuestro motor.

No es una medición automatizable ni sustituye a un SPRT. Es el único contraste
posible contra el rival más fuerte que se ha podido identificar, y por eso vale
la pena hacerlo bien.

**Estado: protocolo escrito, no ejecutado.** Los resultados se anotan en §5 de
este mismo fichero según se vayan jugando.

## 0. Antes de empezar: conseguir la app correcta

- El paquete es **`com.yernar.master2`** (Toguz Kumalak Master Pro); la versión
  no-Pro es `com.yernar.mastertk`. Autor: Yernar Shambayev.
- **Solo hay evidencia de versión Android.** No se encontró ninguna ficha de
  App Store, así que con el iPhone no basta: hace falta un dispositivo Android
  o un emulador en el PC.
- **No existe APK de fuente oficial**: los que circulan son mirrors de terceros
  (`docs/contendientes-externos.md` §3.2). La vía limpia es Google Play en un
  Android real. No se recomienda ningún mirror.
- Anotar al empezar: versión de la app, nivel de dificultad elegido y si tiene
  libro de aperturas activable (su ficha dice que lo trae, y eso cambia el
  carácter de las primeras jugadas).

## 1. Fase A — verificar el reglamento ANTES de medir

Esto va primero y no es opcional. Si la app juega con reglas distintas, el
marcador no mide fuerza: mide desacuerdo de reglas. Es lo mismo que se hizo con
el puente AlphaZero en la Fase 2.

Cada punto de abajo es una de las dudas abiertas de
`docs/rules-open-questions.md`. La app es **evidencia sobre qué hace un
programa campeón**, no una resolución: según el brief §8, una duda de reglas se
cierra con reglamento de federación, nunca por observación propia. Lo que se
observe se anota como dato en la entrada correspondiente, sin cambiar el valor
por defecto.

| Duda | Qué observar en la app | Nuestro valor por defecto |
| --- | --- | --- |
| **Q1** | Cuando la última piedra deja un hoyo rival en 3 y el hoyo es elegible, ¿la app **siempre** crea tuzdik, o a veces sigue sin crearlo? | `tuzdik_mandatory = true` (obligatorio) |
| **Q2** | Al crear el tuzdik, ¿su kazan sube 3 en ese mismo instante, o las 3 piedras se quedan en el hoyo? | `tuzdik_captures_on_creation = true` (suben) |
| **Q4** | Si una jugada alcanza 82 y a la vez deja al rival sin piedras, ¿qué marcador registra? | umbral primero, sin recoger el resto |
| **Q5** | ¿Declara tablas por repetición? ¿Corta la partida por número de jugadas? | `max_plies = 500`, sin regla de repetición |
| **Q6** | Al capturar un hoyo par, ¿se lleva **todas** las piedras o deja una? | `capture_leaves_one = false` (se lleva todas) |
| **Q7** | Con 18+ piedras sembradas (vuelta completa), ¿cuenta el estado final del hoyo para el tuzdik? | sí, cuenta el estado final |
| **Q8** | Solo si se prueba también su app de Bestemshi (`com.yernar.bestemsh`): ¿prohíbe el tuzdik en el último hoyo de la fila? | `forbid_last_pit_tuzdik = true` |

Comprobaciones adicionales que no son dudas abiertas pero sí pueden diferir:

- **Umbral de victoria**: que sea 82 y no otro número.
- **Prohibición del noveno hoyo**: que no deje crear tuzdik en el hoyo 9.
- **Tuzdik simétrico**: que no deje crear tuzdik en el hoyo espejo del que ya
  tiene el rival.
- **Un solo tuzdik por jugador y partida.**

**Cómo comprobarlo sin gastar partidas serias**: jugar 2 o 3 partidas informales
con el único objetivo de provocar estas situaciones, e ir comparando cada
posición con la que muestra `tk-play`. Si `tk-play` rechaza como ilegal una
jugada que la app acaba de hacer, o si los kazanes se separan, **ahí está la
discrepancia** — se anota y se para hasta entenderla.

Si aparece una discrepancia de reglas, **la medición de fuerza no empieza**
hasta resolverla: no tiene sentido medir dos motores que juegan a juegos
distintos.

## 2. Fase B — montar nuestro lado en su versión más fuerte

Master Pro no es un motor de investigación: es un producto con niveles. No hay
forma de igualar el tiempo de reflexión, así que no se finge que la haya. Se
pone nuestro motor en su configuración más fuerte, se le da un presupuesto
generoso y **se anota honestamente que la comparación no es a igualdad de
tiempo**.

```sh
cargo build --release -p tk-play -p tk-engine
```

```sh
./target/release/tk-play play \
  --engine target/release/tk-engine \
  --opt NetFile=experiments/nets/kazakh/az-gen7.onnx \
  --opt BookFile=experiments/books/kazakh/az-gen7.tkbk \
  --ruleset kazakh \
  --tc movetime=2000 \
  --color white \
  --name "Master Pro nivel expert" \
  --out experiments/results/manual/master-pro-01.tkn
```

Lo que hay que entender de este comando, porque los papeles están invertidos
respecto al uso normal de `tk-play`:

- **`--color` es el lado que juega Master Pro**, no el tuyo. Tú solo tecleas
  sus jugadas.
- **`--name` es el nombre que va a la cabecera del `.tkn`.** Ponle el nivel de
  dificultad dentro, porque es el dato que distingue una tanda de otra.
- `--opt NetFile=` carga la red campeona de la Fase 5. Sin esa opción,
  `tk-engine` juega con alfa-beta clásico y estás midiendo otra cosa.
- `--opt TbPath=` se puede añadir si quieres la sonda de tablas de finales.
- `--tc movetime=2000` es una propuesta, no un dogma: elige un presupuesto y
  **mantenlo fijo en toda la tanda**. Cambiarlo a mitad invalida la
  comparación.

Al terminar cada partida, validar el fichero:

```sh
./target/release/tk-tools tkn check --quiet experiments/results/manual/master-pro-01.tkn
```

Y para el análisis posterior, dónde se perdió o se ganó:

```sh
./target/release/tk-play analyse --tkn experiments/results/manual/master-pro-01.tkn \
  --engine target/release/tk-engine \
  --opt NetFile=experiments/nets/kazakh/az-gen7.onnx \
  --tc movetime=2000 --threshold 1.0
```

## 3. Disciplina de la tanda

- **La unidad es el par, no la partida.** Misma apertura jugada dos veces con
  los colores intercambiados. Es el invariante de la arena
  (`CLAUDE.md` §Invariantes) y aquí se respeta igual: sin eso, una tanda corta
  mide sobre todo quién empezó.
- **Un solo nivel de dificultad por tanda.** Si quieres probar varios niveles,
  son tandas separadas con ficheros separados.
- **Anotar cuánto tarda la app en responder**, aunque sea a ojo ("instantáneo",
  "~2 s", "~10 s"). Sin ese dato la comparación no se puede interpretar
  después.
- **Errores de transcripción**: son el riesgo real de este método. Si te
  equivocas al copiar una jugada, la partida deja de ser válida como medición.
  Anótalo y descártala; es preferible a una tanda contaminada.

## 4. Qué puede y qué no puede demostrar esta medición

Conviene tenerlo claro antes de jugar, para no sacar del resultado más de lo
que da:

- La Fase 5 midió, con un control nulo de dos redes byte a byte idénticas, que
  **un partido de 24 pares no distingue nada por debajo de ~100 Elo**
  (`experiments/az-training.md`). A mano se jugarán bastantes menos.
- Por tanto, esto **no va a dar un Elo**. Da una respuesta binaria y gruesa:
  o lo barremos, o no lo barremos.
- **Un 16-0 o un 12-0 sí es concluyente** en el sentido que importa: significa
  que el programa campeón documentado no nos hace partido.
- **Un 10-6 no significa casi nada** con esa muestra, y así habría que
  registrarlo, sin redondearlo a una conclusión.
- Nada de esto entra en `experiments/ELO.md`, que es para mediciones
  reproducibles por SPRT. Los resultados de aquí se quedan aquí, marcados como
  lo que son: contraste manual contra un rival cerrado.

## 5. Resultados

Pendiente de jugar. Plantilla por tanda:

### Tanda N — <nivel de dificultad>, <fecha>

- Versión de la app, nivel, libro de aperturas activado sí/no:
- Nuestra configuración (`NetFile`, `BookFile`, `TbPath`, `--tc`):
- Tiempo de respuesta observado de la app:
- Reglamento: verificado en Fase A sí/no, discrepancias encontradas:

| Par | Color de Master Pro | Resultado | Marcador | Fichero `.tkn` | Notas |
| --- | --- | --- | --- | --- | --- |
| 1 | blancas |  |  |  |  |
| 1 | negras |  |  |  |  |

Lectura de la tanda:
