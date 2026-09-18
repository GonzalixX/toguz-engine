# Aperturas: qué dicen las fuentes públicas, y qué juega nuestro motor

Contraste exigido por `docs/adr/0018-libro-de-aperturas.md` §D5: el libro se
compara con el conocimiento de maestros y, si discrepa, **la discrepancia se
documenta y se investiga, no se ajusta el libro a mano**. Investigado el
2026-09-18.

## Resumen

1. **No hay desajuste de notación.** Era la hipótesis más probable y queda
   descartada con la definición que da la propia fuente: su `1.76` es nuestra
   `76`.
2. **Toda la afirmación rastrea a un único autor y un único artículo.** No hay
   segunda fuente independiente que la corrobore ni que la contradiga.
3. **La discrepancia es parcial, y esa es la parte interesante:** coincidimos en
   lo que la fuente afirma con más rotundidad y discrepamos en dos jugadas
   concretas.
4. **La literatura pública sobre aperturas de este juego es extremadamente
   pobre.** Eso es, en sí mismo, un resultado relevante para un proyecto cuyo
   objetivo declarado es atacar un hueco del estado del arte.

## La fuente, y hasta dónde llega

Todo lo que el brief §5 Fase 2 atribuye al "conocimiento de dominio de
maestros" procede de **Yernar Shambayev** —autor del programa campeón del
mundo, Pardubice 2015 y 2019— en **un solo artículo**, republicado por él mismo
en varias plataformas entre 2023 y 2024: Sports.ru, Habr (ruso e inglés), DTF y
Деловая неделя. Una sexta aparición (znanija.com) es una copia de terceros del
mismo párrafo.

Lo que dice, literalmente:

> «Самый распространенный и, видимо, лучший дебют — это **1. 76**.»
> («La apertura más difundida y, **al parecer**, la mejor es 1.76.»)

- `1.43`: «extremadamente desagradable para las negras».
- `1.87` y `1.21`: «merecen atención».
- `1.32`, `1.54`, `1.65`, `1.98`: el grupo flojo.
- `1.19`: «pierde casi de inmediato».

**Dos matices de la propia fuente que el brief no recogía** y que cambian cómo
hay que leerla:

- El autor **se cubre**: «al parecer», no «es». No lo presenta como resultado de
  una búsqueda exhaustiva ni como veredicto de su motor.
- En la tercera parte de la serie encuadra el conocimiento de apertura como
  saber práctico: «mediante prueba y error la gente determinó aperturas
  fiables». Es tradición de jugadores fuertes, no análisis publicado.

Existen dos productos comerciales posteriores del mismo autor que podrían ir
mucho más lejos —una aplicación de aperturas «hasta 15 jugadas, miles de
variantes», **retirada de Google Play en noviembre de 2024**, y un libro sin
vista previa— pero **no son verificables**: no se pudo acceder al contenido de
ninguno de los dos.

La otra plataforma con material de estrategia, Toguz Arena, tiene una página de
teoría de aperturas, pero da **principios generales y ninguna jugada concreta**:
control de los hoyos 4-6, amenaza temprana de tuzdik, no mover pronto desde el
hoyo 9, mantener flexibilidad. Ni menciona `1.76`. Y nótese que su principio de
centro señala los hoyos 4-6, no el 7, que es el origen de `76`.

**Dónde no hay nada:** Wikipedia, la guía de la federación kirguisa, los
reglamentos de las federaciones kazaja y kirguisa, y la literatura académica. No
se ha encontrado ningún libro de aperturas de federación ni artículo académico
sobre teoría de aperturas de este juego.

## La comprobación de notación

Era la trampa más probable, así que se comprobó explícitamente. Shambayev define
su notación en el propio artículo:

> «1.76. Aquí: 1 = número de jugada, 7 = número del hoyo desde el que se hizo la
> jugada, 6 = número del hoyo donde cayó la última bola repartida.»

Es estructuralmente idéntica a la del proyecto: origen y destino, cada hoyo
numerado dentro de su propia fila. Sin numeración continua 1-18, sin espejo, sin
contar desde el lado del rival. Y la aritmética cuadra: vaciar el hoyo 7 con
nueve piedras deja una en el 7, dos en los propios 8 y 9, y las seis últimas en
los hoyos 1-6 del rival, acabando en el 6 rival. Las nueve jugadas que enumera
son exactamente las nueve legales desde la posición inicial.

Indicio adicional, indirecto pero fuerte: los recuentos de *perft* de Shambayev
coinciden **exactamente** con los de `tk-core` hasta la semijugada 11, lo que
solo es posible si la semántica de siembra, captura y tuzdik es la misma.

**Conclusión: la discrepancia es real, no un artefacto de notación.**

## Contraste con nuestro libro

| Jugada | Shambayev | `az-gen7`, valor | puesto |
| --- | --- | ---: | --- |
| `43` | muy fuerte | **+20,82** | 1ª de 9 |
| `21` | fuerte («merece atención») | +17,68 | 2ª |
| `54` | **flojo** | +11,13 | **3ª** |
| `98` | flojo | −14,19 | 4ª |
| `65` | flojo | −18,55 | 5ª |
| `87` | fuerte («merece atención») | −25,24 | 6ª |
| `76` | **la mejor** | **−28,40** | **7ª** |
| `32` | flojo | −33,70 | 8ª |
| `19` | **pierde casi de inmediato** | −47,21 | **9ª (la peor)** |

Los valores son los del libro reconstruido guardando las nueve jugadas
(`--save-per-position 9`, misma expansión y presupuesto que el libro medido:
`--depth 6 --tc movetime=800`). Antes solo se guardaban tres, así que el valor
que nuestra propia búsqueda le daba a `76` se calculaba y se descartaba.

### Aviso de unidades, que cambia cómo se lee la tabla

**Esas cifras no son piedras**, aunque la escala lo aparente. Las produce el
agente `az`, cuya cabeza de valor aprende el **resultado de la partida**, no el
margen material, reescalado luego por las piedras en juego (desviación de
ADR 0016 D2, documentada en su addendum «Pasos 6 y 7»). Así que `−28,40` no
significa «voy 28 piedras por debajo»: significa algo más parecido a **−17,5 %
de resultado esperado**.

Dos indicios de que la lectura material es imposible: entre la tercera (+11,13)
y la cuarta (−14,19) hay 25 «piedras» de salto entre dos primeras jugadas, lo
cual como margen material es absurdo; y ninguna primera jugada de un juego
equilibrado pierde 47 piedras.

Esto no resuelve la discrepancia, pero fija la unidad: lo que nuestro motor dice
de `1.76` es «espero terminar peor», no «voy 28 piedras abajo». Cualquier
contraste futuro con la literatura debería empezar por acordar en qué unidad se
habla, porque la fuente no da ninguna cifra y nosotros damos una que no es la
que parece.

**Dónde coincidimos, y no es poco:** `19` es la peor para los dos. `43`, `21` y
`87` están arriba en los dos. Que un motor neuronal entrenado por autojuego, que
nunca vio ese texto, reproduzca la jerarquía que jugadores humanos fuertes
fijaron por prueba y error durante décadas es evidencia de que el libro captura
algo real del juego y no ruido.

**Dónde discrepamos:** en dos jugadas, y de forma simétrica. `76` —la cima para
la fuente— nos sale penúltima; `54` —el grupo flojo para la fuente— nos sale
tercera.

## Qué se puede y qué no se puede concluir

No hay evidencia para decidirlo, y conviene no fingir que la hay. Las tres
hipótesis que quedan abiertas:

1. **`1.76` era lo mejor para el motor de su época** (alfa-beta clásico,
   2011-2019) y el nuestro, con más profundidad y mejor evaluación, ha
   encontrado algo mejor.
2. **`1.76` refleja popularidad y tradición más que fuerza medida.** Es lo que
   sugiere la redacción del propio autor: «la más difundida y, al parecer, la
   mejor», y aperturas fiables halladas «por prueba y error».
3. **Hay un matiz que no hemos visto**: diferencia real pero pequeña,
   indistinguible en la práctica humana, o algún detalle de reglamento.

Lo que sí se puede afirmar: **la fuente con la que discrepamos es bastante más
débil de lo que el brief hacía parecer.** No es un consenso ni un análisis
publicado: es la opinión matizada de un experto real, en un blog personal,
republicada por él mismo, sin segunda fuente ni cifra que la respalde, y sin
ninguna razón técnica publicada de por qué `76` sería superior ni de por qué
`54` sería flojo.

**Decisión: el libro no se toca** (ADR 0018 §D5). Ni por discrepar con una
fuente única, ni —sobre todo— porque el libro está medido: gana +372,2 Elo
[+326,9, +429,4] por SPRT contra jugar sin él. Ajustarlo a mano para que se
parezca a un blog sería sustituir una medición por una opinión.

**Qué lo cerraría de verdad**, si alguna vez importa: acceso al contenido de la
aplicación de aperturas retirada o del libro del mismo autor, que según su
descripción llegan hasta la jugada 15 con miles de variantes; o jugar la línea
`1.76` contra la nuestra en la arena con presupuesto alto y ver quién tiene
razón, que es una medición que esta máquina sí puede hacer.

## Fuentes

- Shambayev, «Тогызкумалак — игра, которую невозможно не полюбить»:
  [sports.ru](https://www.sports.ru/health/blogs/3229359.html) ·
  [habr.com (ru)](https://habr.com/ru/articles/800993/) ·
  [habr.com (en)](https://habr.com/en/articles/800993/) ·
  [dtf.ru](https://dtf.ru/games/2564903-igra-kotoruyu-nevozmozhno-ne-polyubit) ·
  [dn.kz](https://dn.kz/news/archive/togyzkumalak-igra-kotoruyu-nevozmozhno-ne-polyubit/) ·
  [dn.kz, parte 3](https://dn.kz/news/archive/togyzkumalak-igra-kotoruyu-nevozmozhno-ne-polyubit-3-/)
- Toguz Arena, teoría de aperturas (principios generales):
  [toguzkumalak.com/wiki](https://toguzkumalak.com/wiki/)
- Aplicación «ToguzKumalak Openings», retirada, contenido no verificable:
  [appbrain](https://www.appbrain.com/app/toguzkumalak-openings/com.yernar.opentk)
- Libro «Togyz Kumalak for Newbies», sin vista previa:
  [amazon](https://www.amazon.com/Togyz-Kumalak-Newbies-Step-step/dp/B0FRSK6WGH)
- Sin teoría de aperturas: [Wikipedia](https://en.wikipedia.org/wiki/Togyzkumalak) ·
  [guía de toguzkorgool.com](https://www.toguzkorgool.com/en/game-guide)
