# Ancla externa contra Toguz Arena: por qué no sirve, y qué sí sacamos

**Conclusión de una línea: no hay resultado de ancla externa utilizable.** El
rival accesible en esta plataforma es débil y está limitado por arriba, y el
ejercicio se detuvo por decisión antes de terminar ninguna partida. Lo que sí
hay, y es el motivo de que este documento exista, son tres hallazgos de método
(§3, §4, §5) que condicionan a cualquiera que quiera medir contra este sitio.

- **Fecha:** 2026-09-18
- **Plataforma:** Toguz Arena — <https://toguzkumalak.com/>
  (backend de partidas: `victorious-perception-production-e721.up.railway.app`)
- **Reglamento:** kazajo (`kazakh`), 2×9 hoyos, 162 piedras, umbral 82.
- **Higiene:** **no se creó ninguna cuenta**, no se introdujo ningún dato
  personal en ningún formulario, y el consentimiento de cookies quedó en
  `essential` (solo las necesarias). No se reclamó ningún bono ni moneda del
  sitio. Tampoco se jugó **ninguna** partida contra una persona: ver §7.

## 1. Nuestra configuración

| Elemento | Valor |
| --- | --- |
| Motor | `./target/release/tk-engine` (TKP), `tk-engine 0.0.1` |
| Agente | Gumbel AlphaZero (`az`) |
| Red | `experiments/nets/kazakh/az-gen7.onnx` (red campeona de la Fase 5) |
| Tablas de finales | `experiments/tablebases/kazakh` (`TbPath`) |
| Libro de aperturas | `data/books/kazakh-az-gen7-book-fixed.tkb` (`BookFile`) |
| Reglamento | `Ruleset = kazakh` |
| Control de tiempo | `go movetime 5000` (partidas 1 y 2), `4000` (partida 3) |
| Hash | 256 MB (por defecto) |

El motor se consultó **sin estado**, una invocación por jugada, reconstruyendo
la partida desde el inicio cada vez:

```
printf 'tkp\nsetoption name Ruleset value kazakh\nsetoption name NetFile value experiments/nets/kazakh/az-gen7.onnx\nsetoption name TbPath value experiments/tablebases/kazakh\nsetoption name BookFile value data/books/kazakh-az-gen7-book-fixed.tkb\nnewgame\nposition startpos moves <historial>\ngo movetime 5000\nquit\n' | ./target/release/tk-engine
```

Se empezó usando el modo de sesión externa de `tk-play serve`
(`POST /api/new` con `mode=external`), pero el servidor local se reinició a
mitad (recompilación de `tk-play.exe`) y se llevó la sesión por delante. Por
eso se pasó al camino TKP directo, que no tiene ese problema. **Consecuencia:
no hay `.tkn` guardado de ninguna partida**; el registro está en este fichero.

## 2. El rival y las vías de acceso

Hay dos entradas distintas al juego contra la IA, y las dos acaban en el mismo
sitio:

1. **«Без регистрации»** (sin registro), en la portada. Mete directo en una
   partida contra `ai.lv7`. La interfaz le pone un nombre de fantasía distinto
   cada vez (`GPTChat Пророк`, `Ансамбль Мудрецов`…), pero la clave de
   internacionalización sin traducir que muestra el propio sitio es
   `ai.lv7_label`, y su ficha declara **ELO ~1200**.
2. **«Против компьютера» → «Sage Training»**, disponible una vez el sitio te
   provisiona un perfil anónimo (lo hace solo, ver §6). Ofrece una escalera de
   **ocho niveles** con descripciones y Elo propios:

   | Tier | Nombre | Descripción declarada |
   | --- | --- | --- |
   | 01 | Случайный бот | jugadas caóticas, sin estrategia |
   | 02 | Начинающий стратег | reglas y ataques simples |
   | 03 | Опытный игрок | **ELO ~1500**, calcula 2-3 jugadas |
   | 04 | Мастер тактик | combinaciones y trampas |
   | 05 | Claude Воин | análisis neuronal profundo |
   | 06 | Gemini Оракул | soluciones y patrones no estándar |
   | 07 | GPTChat Пророк | visión probabilística de la posición |
   | 08 | Ансамбль мудрецов | **ELO ~2500**, consenso de todos los anteriores |

## 3. Hallazgo 1: no se puede jugar contra el nivel alto, y el sitio no lo dice

**Este es el punto más importante del documento.** Ninguna de las dos formas
de elegir nivel funciona: la interfaz **acepta la selección, no da ningún
aviso, y el servidor sigue creando la partida en el nivel medio**.

### 3.1. El selector de la pantalla de partida

La pantalla de partida tiene un desplegable «Сложность бота» con
`easy` / `medium` / `hard` («Лёгкая» / «Средняя» / «Сложная»).

- Seleccionar **`easy` sí se aplica**: el `POST /api/games/<id>/difficulty`
  responde `200` y el estado del servidor pasa a **`ai_level = 1`**.
- Seleccionar **`hard` no se aplica**: la misma petición responde igualmente
  **`200`**, pero al releer `GET /api/games/<id>` el servidor sigue en
  **`ai_level = 2`**, y el `<select>` **vuelve solo a «Средняя»** en cuanto
  React se resincroniza. No aparece ningún mensaje, ni candado, ni mención a
  que haga falta cuenta.
- Se intentó **cuatro veces**, por **dos caminos distintos de la propia
  interfaz** (evento de cambio nativo sobre el `<select>` y la herramienta de
  formulario del navegador), en **dos partidas distintas**. Mismo resultado
  siempre.

### 3.2. La escalera de ocho niveles «Sage Intelligence»

Se seleccionó el **Tier 08 «Ансамбль мудрецов», ELO ~2500** y se pulsó
«Enter Combat». La partida creada (`29d6c706`) tiene en el servidor:

```
"ai_level": 2,  "ai_model": "ai-level-2"
```

y su propia cabecera dentro de la partida muestra **«ELO: ~1200»**, que es lo
que muestra el nivel medio, contradiciendo el «~2500» de la pantalla de
selección que acabas de usar.

### 3.3. Por qué importa

Sin cuenta, **el rival está fijado en `ai_level = 2`** (~1200 Elo declarado) y
no hay forma de subir de ahí, ni por el desplegable ni por la escalera de ocho
niveles. Y lo grave no es el límite: es que **la interfaz simula que lo has
cambiado**. Quien mida contra esta plataforma creyendo que se enfrenta al
nivel difícil, o al «ansamble de sabios de 2500 Elo», **estaría publicando una
cifra falsa** sin ninguna señal de que algo va mal.

> Matiz de honestidad: esto está comprobado **sin cuenta**, que es la
> condición en la que se hizo el ejercicio. **No se probó con cuenta**, porque
> no se creó ninguna. Lo que queda demostrado es que sin registro el nivel no
> sube y el sitio no avisa; si con cuenta funciona o no, este documento no lo
> sabe.

## 4. Hallazgo 2: la IA de invitado sale de una caché, y sus partidas no son muestras independientes

Cada jugada de la IA en las partidas de invitado llega etiquetada por el
propio backend como:

```
"source": "guest_ai_cache"
```

es decir, servida desde una caché, no calculada en el momento. Y se comporta
como tal: las partidas 1 y 2, jugando nosotros la misma apertura (`43`, del
libro), **repitieron la misma línea jugada por jugada durante las 15 primeras
semijugadas**, con tableros idénticos hoyo a hoyo:

```
43 11 99 24 91x 46 88 59 57 63 82 38 92 95 15 …
```

y solo se separaron en la semijugada 16 (partida 1: negras `81`; partida 2:
negras `91`). O sea: **no es determinismo perfecto, pero sí un prefijo largo
idéntico**; las respuestas están fuertemente correlacionadas entre partidas.

Consecuencia metodológica, que es lo que hay que retener: **dos partidas de
invitado contra este rival no son dos muestras independientes**. No se pueden
sumar como si lo fueran, ni meter en un cálculo de Elo o un SPRT: cualquier
número salido de ahí estaría inflado, porque en buena parte es la misma
partida contada varias veces. Para obtener partidas realmente distintas habría
que variar nuestro propio lado (por ejemplo jugar sin libro), no repetir.

## 5. Hallazgo 3: la notación y las reglas cuadran, cero divergencias

Era el riesgo que más se vigilaba, y es el único resultado positivo del
ejercicio. La comprobación **no** fue mirar la pantalla: fue poner nuestro
propio núcleo a leer el tablero del sitio.

En **cada jugada** se hicieron tres comprobaciones:

1. **El tablero de la web, leído por `tk-core`.** El backend expone el estado
   exacto (`white_pits`, `black_pits`, kazanes, tuzdik; un `-1` en el array de
   un hoyo marca que ese hoyo es tuzdik) en `GET /api/games/<id>`. Con eso se
   construyó el **TK-FEN** correspondiente y se pasó por `tk-tools tkfen`, que
   imprime el tablero hoyo a hoyo, los dos kazanes y el tuzdik, y lista las
   jugadas legales. Si nuestra lectura del tablero de ellos fuese incompatible
   con nuestras reglas, el TK-FEN no se construiría o daría otra posición.
2. **La jugada del motor tiene que ser legal ahí.** La jugada se pidió por el
   camino **independiente** `position startpos moves <historial>` —nuestra
   propia reconstrucción de la partida, no el tablero de ellos— y se exigió
   que apareciese en la lista de legales del TK-FEN de la web. Si los dos
   tableros se hubieran separado, la jugada habría dejado de ser legal casi
   con seguridad, y ahí se paraba.
3. **La siembra del rival, rehecha a mano** desde el tablero anterior ya
   acordado (reparto, captura por paridad, creación de tuzdik) y comparada
   contra el de la web.

**Resultado: cero divergencias en unas 45 semijugadas** de las dos partidas de
invitado. Ninguna jugada falló ninguna de las tres comprobaciones.

Esto tiene valor por sí solo: **confirma que interpretamos el reglamento
kazajo igual que ellos** —orden de siembra, captura cuando el último hoyo
sembrado del rival queda par, tuzdik cuando queda en tres, prohibición del
hoyo 9, un solo tuzdik por bando, las piedras que caen en un tuzdik van al
kazán de su dueño— y que nuestra notación traduce sin pérdida.

La correspondencia establecida, para quien la necesite después:

- Nuestra notación es `origen`+`hoyo de caída`, cada uno 1–9 **dentro de su
  propia fila**; sufijo `x` cuando la jugada crea tuzdik.
- Hoyo *N* nuestro = hitbox `classic-pit-hitbox-bottom-(N-1)` de la web = la
  casilla rotulada *N* en la fila de abajo.
- La fila de arriba (rival) está rotulada **9…1 de izquierda a derecha**.
- En la API del sitio, la jugada se identifica solo por el **hoyo de origen**
  (campo `notation`, un dígito); el hoyo de caída hay que derivarlo.

## 6. Hallazgo 4: las partidas de invitado no se pueden reanudar

La aplicación es una SPA que **no tiene ruta por URL para una partida**:
`location.pathname` es `/` durante toda la partida, y `/game/<id>` devuelve
`404`. El identificador de la partida vive **solo en el estado de React**, y no
se guarda en `localStorage` ni en cookie. Por tanto:

- Si se cierra la pestaña, la partida se pierde aunque siga viva en el
  servidor (`status: in_progress`).
- Si la SPA se vuelve a montar, igual. Y se vuelve a montar sola: a mitad de
  la sesión el sitio **provisionó un perfil anónimo** por su cuenta, cambió la
  portada por una pantalla de aplicación (Arena / Battle / Oracle / Nexus),
  hizo desaparecer el botón «Без регистрации», y creó una partida nueva.

Así se perdieron las dos partidas de §7, ninguna por un problema de tablero.

## 7. Estado real de las partidas: no hay resultado utilizable

**Ninguna partida llegó a terminar.** No hay marcador final, ni resultado que
pueda usarse como ancla externa. Esto es lo que hay, sin adornar:

### Partida 1 — `d5d3284d`, nosotros blancas, `ai_level = 2`, con libro, 5 s/jugada

Cortada en la jugada 36 (semijugada 70) al cerrarse la pestaña (§6). **Sin
ninguna discrepancia de tablero.** Marcador en ese momento: **blancas
(nosotros) 78 — negras 38**, umbral 82, con 46 piedras en el tablero y un
tuzdik nuestro en el hoyo 1 del rival. El motor evaluaba la posición como
ganada (score saturado) desde la jugada 12.

```
 1. 43  11     2. 99  24     3. 91x 46     4. 88  59
 5. 57  63     6. 82  38     7. 92  95     8. 15  81
 9. 91  48    10. 27  51    11. 39  62    12. 82  83
13. 89  91    14. 51  46    15. 89  57    16. 23  36
17. 41  69    18. 89  72    19. 56  92    20. 76  91
21. 23  82    22. 78  91    23. 89  57    24. 89  23
25. 23  91    26. 12  89    27. 23  91    28. 12  79
29. 68  91    30. 78  36    31. 67  78    32. 78  91
33. 67  81    34. 82  91    35. 78  61    36. (cortada)
```

Posición alcanzada: `0,2,6,3,3,0,1,2,14/0,0,1,5,3,1,2,2,1 78 38 1 - w 36`

### Partida 2 — `b8de205d`, nosotros blancas, `ai_level = 2`, con libro, 5 s/jugada

Cortada en la jugada 11 (semijugada 20) al remontarse la SPA (§6). Marcador:
**blancas 60 — negras 16**. Réplica exacta de la partida 1 hasta la semijugada
15 (§4).

```
 1. 43  11     2. 99  24     3. 91x 46     4. 88  59
 5. 57  63     6. 82  38     7. 92  95     8. 15  91
 9. 38  49    10. 34  51    11. (cortada)
```

Posición alcanzada: `1,15,0,7,5,16,15,3,3/0,2,3,1,1,5,5,2,2 60 16 1 - w 11`

### Partida 3 — `29d6c706`, Tier 08 seleccionado (= `ai_level 2` de verdad, §3.2)

Dos semijugadas jugadas (`43`, negras `22`) y detenida por decisión. Sirvió
para el hallazgo §3.2 y para un dato menor: en esta variante la API
(`time_control: "blitz"`, reloj de 5 minutos) **no expone el tablero** —
`GET /api/games/<id>` no trae campo `board` y `/history` solo devuelve el hoyo
de origen de cada jugada—, así que la verificación de §5 habría que hacerla
por pantalla, no por API.

### Nada contra personas

Al buscar la entrada de juego contra la IA en la interfaz nueva se abrió sin
querer el emparejamiento contra humanos («Поиск соперника»). **Se canceló de
inmediato**, antes de emparejar. No se jugó ni una jugada contra una persona,
y no se debe: retransmitir las jugadas de un motor contra un humano que no lo
sabe es hacer trampas, no medir.

## 8. Lectura honesta

**Del rival.** Con lo visto —una partida ganada de calle hasta la semijugada
70 y otra que la repetía— `ai.lv7` a nivel medio es **débil**. Se le nota
sobre todo en el tuzdik: dejó que le hiciéramos tuzdik en su hoyo 1 en la
tercera jugada, que es el peor sitio posible para él, y no consiguió tuzdik
propio en toda la partida. Tampoco anticipa capturas por paridad: repetidas
veces dejó hoyos suyos en número par al alcance de nuestra siembra. Lo único
que hizo con constancia fue la captura pequeña de nuestro hoyo 1 (`91`, `81`),
que era su único contrajuego. En la jugada 9 el marcador ya era 45–14.

**Lo que NO puede concluirse de aquí.**

1. **Nada, en sentido estricto, sobre nuestra fuerza.** No hay ni una partida
   terminada. No hay resultado.
2. **Nada sobre la plataforma «con red neuronal» en su nivel serio.** Solo se
   pudo medir `ai_level = 2`; los niveles altos no se aplican sin cuenta y el
   sitio no avisa (§3).
3. **Nada estadístico, aunque hubiera habido resultados.** Las partidas de
   invitado comparten prefijo (§4): no son muestras independientes y no
   admiten Elo ni SPRT.
4. **Nada comparable en tiempo.** Nosotros jugábamos a 4-5 s por jugada con
   red, tablas y libro; el rival responde instantáneo desde una caché. No es
   un control de tiempo comparable en ningún sentido.
5. **El «~1200» (o el «~2500») es de su escala interna**, sin relación
   conocida con la nuestra ni con ninguna escala publicada.

## 9. Recomendación para quien venga detrás

**Para el ancla externa del brief §7.5, las plataformas web gratuitas no
sirven.** No por hostilidad, sino por tres razones estructurales que este
ejercicio deja documentadas: el nivel alto no es accesible y el sitio finge
que sí (§3); el rival accesible sale de una caché y sus partidas no son
independientes (§4); y las partidas no se pueden reanudar, así que cualquier
interrupción tira el trabajo (§6). A eso se añade que el canal es manual, de
una jugada cada varios segundos de reloj de pared, lo que hace inviable
cualquier tamaño de muestra que dé un intervalo útil.

**El ancla externa de verdad que este proyecto ya tiene es el motor AlphaZero
de terceros por el puente TKP (`python/alphazero-bridge/`)**: es automatizable,
corre en la arena con pares e igualdad de condiciones, y ya está medido —
`docs/plans/fase-2.md` §Cierre y §Desviaciones, cifras en
`experiments/ELO.md`. Si en algún momento se quiere una segunda ancla, el
criterio debería ser el mismo: un motor que hable un protocolo y se pueda
lanzar mil veces, no una web que hay que clicar.

Lo único que este ejercicio aporta y el puente TKP no puede aportar es §5: la
confirmación, contra una implementación independiente y ajena, de que nuestro
reglamento kazajo y nuestra notación son los mismos que usa el resto del
mundo. Eso sí se consiguió, y con cero divergencias.
