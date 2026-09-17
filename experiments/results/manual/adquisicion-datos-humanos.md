# Adquisición de datos humanos: PlayOK, igGameCenter, playstrategy.org

Fase 6, Paso 5. El brief (§5 Fase 6 y §8) exige preguntar a Gonza antes de
escribir cualquier cosa que acceda a servicios de terceros, así que **este
documento termina en una pregunta, no en una decisión**. No se ha ejecutado ni
probado ningún acceso automatizado: solo se ha caracterizado qué permitiría y
qué exigiría cada vía.

Fecha: 2026-09-17. Método: fuentes primarias de cada sitio cuando fueron
accesibles; `robots.txt` como señal técnica, nunca como norma legal.

**Limitación declarada, que condiciona lo que sigue:** varias páginas de
igGameCenter y de PlayOK devolvieron HTTP 403 a la lectura automatizada de esta
investigación. Donde eso pasó se dice "no accesible" en vez de reconstruir el
contenido de memoria. "No lo dice" y "no lo he podido leer" son respuestas
distintas y ambas aparecen abajo tal cual.

## PlayOK (playok.com)

Sitio polaco, antes Kurnik, con sección de Togyzkumalak en
`https://www.playok.com/en/togyzkumalak/`.

1. **¿API o exportación oficial?** No se ha encontrado ninguna. La portada
   anuncia "game records" entre sus funciones, pero ni la página del juego ni la
   FAQ (`https://www.playok.com/en/faq.phtml`) documentan cómo exportarlos, ni
   mencionan un API. No hay nada equivalente a `database.lichess.org`.
2. **¿Términos sobre acceso automatizado?** No se ha localizado una página de
   términos de servicio dedicada; solo política de privacidad
   (`https://www.playok.com/en/privacy.phtml`), que **no menciona** scraping,
   bots, acceso automatizado, reutilización de partidas ni entrenamiento de
   modelos. No es que lo permita o lo prohíba: no trata el tema.
   Señal indirecta, y es la más concreta que da el sitio: su `robots.txt`
   incluye `Disallow: /*/game.phtml`, `Disallow: /*/stat.phtml`,
   `Disallow: /*/tour.phtml` y `Disallow: /*/contacts.phtml`. Es decir, pide
   explícitamente que los rastreadores no visiten las páginas de partida. Es una
   directriz para crawlers de indexación, no una prohibición legal de acceso
   programático dirigido, pero apunta en contra.
3. **¿Licencia de las partidas?** Ninguna declarada. Lo único con licencia
   explícita es material no relacionado (las reglas de los juegos, CC
   Attribution-NonCommercial, y el diccionario de los juegos de palabras).

## igGameCenter (iggamecenter.com)

Aloja Toguz Kumalak: `https://www.iggamecenter.com/kk/rules/toguzkumalak`.

1. **¿API o exportación oficial?** Existe una "API Developer Guide" pública pero
   de alcance limitado a clasificaciones, no a partidas:
   `https://iggamecenter.com/en/info/api_top_list` ("get the TOP list of players
   sorted by their score, number of wins, and total number of played games"),
   más una variante por juego documentada para Reversi. No hay evidencia de
   ningún endpoint que exporte movimientos o partidas completas, ni de un
   volcado masivo, ni de guía equivalente para Toguz Kumalak.
2. **¿Términos de uso?** **No accesible**: los intentos de lectura de
   `/en/info/faq`, `/en/info/about` y `/en/info/rules` devolvieron HTTP 403, y
   las búsquedas dirigidas no devolvieron ninguna página de términos indexada.
   No se cita texto porque no se ha podido leer. Su `robots.txt` sí fue
   accesible y solo bloquea `/publish/` y `/work/`.
3. **¿Licencia de las partidas?** No lo dice, y no se ha podido verificar contra
   documento legal por lo anterior.

## playstrategy.org

Es la plataforma con más base para decidir, porque es un *fork* abierto de
Lichess y soporta Togyzqumalaq de forma nativa
(`https://playstrategy.org/variant/togyzkumalak`, familia Mancala junto a Oware
y Bestemshi).

1. **¿API o exportación oficial?** Sí, documentada en
   `https://playstrategy.org/api`, con especificación OpenAPI en el repositorio
   `Mind-Sports-Games/api` (fork del de Lichess). Endpoints de exportación
   confirmados en la especificación: `GET /game/export/{gameId}`,
   `GET /api/games/user/{username}` (PGN o ndjson, con filtros),
   `POST /games/export/_ids` (hasta 300 IDs), `GET /api/games/variant/{variant}`
   (requiere *scope* OAuth privado) y `GET /api/tournament/{id}/games`.

   **Matiz que hay que verificar antes de dar esto por bueno:** la enumeración
   de `perfType` que lista la especificación pública es toda de ajedrez y
   variantes de ajedrez, heredada literalmente del *fork*, y **no incluye ningún
   valor de mancala ni de togyzkumalak**. Puede ser simplemente documentación
   comunitaria desactualizada frente a un backend que sí lo soporta, pero **no
   está confirmado en ningún sentido**: haría falta probar el endpoint real o
   mirar el enum del backend. No hay tampoco evidencia de un volcado masivo
   estilo `database.lichess.org` propio de playstrategy.
2. **¿Términos de uso?** Accesibles en
   `https://playstrategy.org/terms-of-service`. Lo relevante:
   - Los bots **se permiten si se etiquetan**: "This is also the case for
     playing User-developed engine accounts, which must clearly be marked
     'Bot'." Es una regla de transparencia, no una prohibición de automatización.
   - Prohíbe imponer una carga irrazonable sobre la infraestructura, sin dar
     cifras.
   - Sobre contenido: "You retain your rights to any content you submit, post or
     create through the services including chess games", concediendo a la
     plataforma una licencia amplia. **No dice qué licencia tiene un tercero
     para reutilizar esas partidas.**
   - Exportar la notación de las partidas propias es un derecho explícito del
     usuario.
   - **No se encontró ninguna cláusula que prohíba el scraping**, ni ninguna que
     mencione entrenamiento de modelos.
3. **¿Licencia de las partidas?** El **código** está bajo AGPL 3
   (`https://playstrategy.org/source`), lo cual no dice nada de los datos. Para
   las partidas, el ToS solo describe la licencia que el usuario concede *a la
   plataforma*; no declara una licencia abierta para terceros. Diferencia real
   con el original: Lichess sí publica sus volcados bajo CC0 explícito, y
   **playstrategy no ha heredado (o al menos no publicita) ese compromiso**.

## Corpus alternativos

**No existe ningún corpus público y descargable de partidas humanas de
togyzkumalak / toguz korgool** (PGN, SGF ni formato propio) en repositorios
académicos, federaciones ni archivos de campeonatos, pese a buscarlo
dirigidamente. Lo que sí hay, y no sirve para esto:

- `gym-togyzkumalak` (`https://github.com/zhasulan/gym-togyzkumalak`): un
  entorno Gym para aprendizaje por refuerzo, es decir un motor de reglas, no un
  dataset.
- Archivo UNESCO del juego como Patrimonio Cultural Inmaterial: material
  documental y vídeo, no partidas.
- Federación de Toguz Korgool (Biskek, 1993) y campeonatos mundiales bienales
  desde 2010: crónicas y noticias, sin partidas descargables.

Esto importa para la decisión: **no hay un atajo con licencia clara que haga
innecesaria la discusión**. Cualquier partida humana de este juego pasa hoy por
una de las tres plataformas o por generarla uno mismo.

## Opciones para Gonza

La decisión que se te pide: **si autorizar algún mecanismo de adquisición de
partidas humanas para la Fase 6, y con qué alcance**. Ninguna vía se ha probado
ni implementado.

1. **API oficial de playstrategy.org.** Permitiría exportar partidas en
   PGN/ndjson por usuario y, si el filtro por variante funciona de verdad, por
   variante completa, con el mecanismo oficial y su propio *throttling* — la
   vía más parecida a "legítima por diseño". Exigiría: (a) confirmar antes que
   el filtro de mancala funciona, porque la especificación pública no lo
   garantiza; (b) aceptar que la licencia de reutilización por terceros **no
   está declarada** — usar esas partidas para entrenar entra en zona gris salvo
   que se pregunte a los mantenedores; (c) respetar el límite de carga.
2. **Jugar con una cuenta etiquetada como bot y quedarse con las partidas
   propias.** Es la única vía indiscutiblemente lícita: el ToS permite
   explícitamente cuentas de motor etiquetadas y exportar las partidas propias,
   y los rivales aceptan la partida sabiendo que es un bot. Exigiría tiempo de
   calendario, porque es jugar partida a partida, y daría un volumen mucho menor
   que un archivo histórico. Tiene un efecto secundario útil: serviría a la vez
   de ancla externa contra humanos, que el brief §7.5 pide.
3. **Pedirlo directamente** a los mantenedores de playstrategy
   (`contact@playstrategy.org`) o a la Federación de Toguz Korgool. Es la única
   vía que resolvería de raíz la ambigüedad de licencia, y la única que podría
   dar partidas de campeonato. Exige contacto humano, sin garantía de respuesta
   ni de plazo, y no produce nada hasta que alguien conteste.

**No se recomienda ninguna vía sobre PlayOK ni igGameCenter**: ninguna publica
API de exportación ni licencia de datos, sus términos relevantes o no son
accesibles o no tratan el tema, y el `robots.txt` de PlayOK pide explícitamente
que no se visiten las páginas de partida.

**Recomendación del coordinador:** la 3 y la 2 en paralelo — pedirlo por escrito
(que no cuesta nada y puede desbloquear lo mejor) y, mientras, no depender de
ello. La 1 solo después de que alguien conteste sobre la licencia, porque el
proyecto tiene vocación de publicarse y una zona gris de licencia en los datos
de entrenamiento es exactamente el tipo de problema que no conviene heredar.

Mientras no haya respuesta, el libro de aperturas de la Fase 6 (Paso 4) se
construye solo con análisis propio y se contrasta contra el conocimiento de
maestros ya publicado en el brief, y así se dice en el cierre de la fase.
