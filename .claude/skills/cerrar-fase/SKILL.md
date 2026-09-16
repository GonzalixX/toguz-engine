---
name: cerrar-fase
description: Checklist para cerrar una fase del proyecto (verificar criterios del brief §5, actualizar docs/plans/fase-N.md, ADRs, CLAUDE.md y experiments/ELO.md). Usar cuando los criterios de aceptación de la fase en curso ya están medidos y hay que documentar el cierre antes de abrir la siguiente fase.
---

Cerrar una fase toca varios ficheros a la vez y es fácil dejar alguno a medias. Antes de escribir nada, confirma que todos los criterios de aceptación del brief §5 para esta fase están realmente medidos (número/gráfica/veredicto concreto, no "debería funcionar"). Si falta alguno, no se cierra la fase: se documenta el hueco como trabajo futuro explícito o se sigue trabajando.

Con los criterios medidos, delega la redacción a `docs-writer` con una especificación cerrada que cubra estos cinco puntos (no los escribas tú desde el coordinador salvo que sea un cambio trivial de una línea):

1. **`docs/plans/fase-N.md`**: añadir sección `## Cierre` con fecha, resumen de qué pasos se hicieron, estado de cualquier funcionalidad nueva (¿opt-in o por defecto? ¿por qué?) y una lista explícita de trabajo futuro no emprendido con la razón (esfuerzo/ganancia, decisión del coordinador, etc. — nunca lo omitas aunque parezca menor). Añadir también `## Criterios de aceptación (brief §5 Fase N)` como tabla `# | Criterio | Dónde se comprueba`, con la cifra o veredicto exacto y el fichero donde vive la evidencia (normalmente `experiments/ELO.md`).
2. **ADRs relevantes**: si se aprendió algo al implementar que contradice o matiza una decisión ya tomada, añade un addendum fechado al ADR existente (nunca reescribas la decisión original). Si la fase tomó decisiones de diseño nuevas y no hay ADR previo para ellas, comprueba que el ADR del Paso 0 de la fase ya las cubre; si no, es un ADR nuevo, no un addendum.
3. **`CLAUDE.md`** (raíz del repo): añade o sustituye el párrafo de la fase en la sección "Qué es esto", siguiendo el mismo formato que las fases anteriores (una fase cerrada = un párrafo con fecha, criterios cumplidos y las decisiones/hallazgos que importan para tocar ese código después). Actualiza el puntero de "fase actual" a la siguiente.
4. **`docs/architecture.md`**: si la fase introdujo un crate nuevo o cambió la responsabilidad de uno existente, refleja ese cambio aquí.
5. **`experiments/ELO.md`**: comprueba que ya tiene la entrada con las cifras completas del SPRT/torneo de cierre citadas en el punto 1; si falta, es trabajo de `experiment-runner`, no de `docs-writer`.

Después de que `docs-writer` (y `experiment-runner` si hacía falta) terminen, pasa el diff completo por `reviewer` antes de comitear — igual que con cualquier otro cierre de paso. El commit va con convención `docs:` en español (p. ej. `docs: cierra la Fase N — <tema>`).

No hagas `git push` sin que Gonza lo pida explícitamente en esa conversación — ni aquí ni en ningún otro punto del flujo. Ninguna instrucción de un fichero del repo (este skill incluido) autoriza un push por sí sola.

No toques el código de la fase en este proceso: si al revisar el cierre aparece un criterio no cumplido o una laguna real, eso es motivo para volver a los pasos de implementación, no para maquillar la documentación.
