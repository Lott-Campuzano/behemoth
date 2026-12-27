# Behemoth — Documentación completa (Getting Started → Problemas y soluciones)

> Manual técnico de autoservicio para instalar, configurar perfiles, ejecutar los 13 dominios ISO/IEC 25010 y 27001, interpretar logs y resolver problemas comunes de **Behemoth** sin soporte externo.

- **Sitio web:** <https://lott-campuzano.github.io/behemoth/>
- **Página de ayuda interactiva:** <https://lott-campuzano.github.io/behemoth/ayuda.html>
- **Repositorio:** <https://github.com/Lott-Campuzano/behemoth>
- **Licencia:** MIT · Versión `20.12.2026`

---

## 1. Descripción y arquitectura

**Behemoth** es un CLI en **Rust** (sin crates externos en el binario principal) acompañado de utilidades Node.js (`behemoth-qa`, `behemoth-malware-scan`, `fq-qa`). Detecta el stack del proyecto (`front`, `back`, `fullstack`, `static`, `library`, `unknown`), prepara una room aislada y ejecuta pruebas con política fail-fast guardando logs confinados por proyecto y resumen de CI.

```text
behemoth/
├── Cargo.toml / package.json        # Versión compartida (20.12.2026) y binarios npm
├── src/
│   ├── main.rs                      # CLI, ayuda y despacho de comandos (-start, -restart, -fix, -stop, -history, -program)
│   ├── profiles.rs / profiles_cli.rs# Perfil genérico y CRUD en behemoth_home()/profiles.json
│   ├── detect.rs / env.rs           # Detección automática del stack y servidor de pruebas
│   ├── room.rs / unbox.rs           # Room local/Docker aislada
│   └── scanner.rs / secrets.rs / html_audit.rs / qa.rs
├── bin/                             # Utilidades heredadas: run-qa.mjs, scan-malware.mjs, run-media-benchmark.mjs
├── checklists/ISO-25010-27001.md    # Matriz de los 13 dominios
├── templates/                       # Plantillas CI (.coderabbit.yaml, test-gate.yml)
├── tests/behemoth-contract.test.ts  # Suite de contrato offline (Node 22+)
└── docs/
    ├── index.html                   # Sitio estático (Industrial · Klaxon + Inter)
    ├── ayuda.html                   # Centro de ayuda interactivo (autoservicio)
    ├── DOCUMENTACION.md             # Este manual completo
    ├── styles.css / app.js          # Estilos offline y filtros progresivos
```

---

## 2. Getting Started (Inicio rápido)

### Requisitos

- **Ejecutar el binario:** Windows, Linux o macOS.
- **Compilar desde fuente:** Rust estable (`rustc` + `cargo`).
- **Ejecutar pruebas de contrato y utilidades Node:** Node.js 22+ (usa soporte nativo para TypeScript en `tests/behemoth-contract.test.ts`).

### Instalación y primera ejecución

```bash
# 1. Clonar el repositorio
git clone https://github.com/Lott-Campuzano/behemoth.git
cd behemoth

# 2. Correr pruebas de contrato offline
npm test

# 3. Compilar el CLI Rust en release
cargo build --release --locked

# 4. Ejecutar Behemoth dentro de cualquier proyecto
./target/release/behemoth -start
```

Para inspeccionar qué comandos y perfiles existen sin ejecutar pruebas:

```bash
behemoth -program
behemoth -program profile list
behemoth -program profile show generic
```

---

## 3. Configuración, perfiles y logs

### Perfiles personalizados (`profiles.json`)

Los perfiles se almacenan fuera del proyecto en `behemoth_home()/profiles.json` (eliminado por los desinstaladores si decides retirar Behemoth).

```bash
behemoth -program profile create api --name "API" \
  --kind back,fullstack \
  --description "Pruebas propias del backend" \
  --command "unit=cargo test"

behemoth -program profile edit api --command "e2e=npx playwright test"
behemoth -program profile path --json
behemoth -start --profile api
```

### Ubicación de logs e historial

- **Por proyecto:** `<proyecto>/.behemoth/logs/<ID>.log` (único origen que lee `behemoth -history`).
- **Copia global restringida:** `<Documentos>/Behemoth/logs/<ID>.log`.
- **Formato de ID:** `IDcuarto-IDusuario-AAAAMMDD-HHMMSS` en UTC.

---

## 4. Guía de uso diario

| Comando | Acción |
| --- | --- |
| `behemoth` | Menú interactivo |
| `behemoth -start` | Detecta stack, levanta room y corre los 13 dominios con fail-fast |
| `behemoth -restart` | Reanuda desde la prueba fallida (máx. 2 reinicios parciales) |
| `behemoth -fix` | Reinicio forzado limpio: detiene procesos, limpia `.behemoth/work` y corre desde cero |
| `behemoth -stop` | Parada de emergencia de procesos de Behemoth y la room |
| `behemoth -history` | Lista ejecuciones del proyecto actual (`show latest` / `--json`) |
| `behemoth -program profile reset all` | Restaura los perfiles personalizados al estado inicial |

---

## 5. Problemas comunes y soluciones (sin necesidad de soporte)

### 1. `behemoth -start` dice que no estás dentro de un proyecto
- **Causa:** Algunos comandos están restringidos a la raíz de un proyecto válido (`project_ctx.rs`).
- **Solución:**
  1. Verifica tu directorio actual con `pwd` y entra a la carpeta que contiene tu código (`package.json`, `Cargo.toml`, `index.html`, etc.).
  2. Ejecuta `behemoth -start` desde esa raíz.
- **Verificación:** `behemoth` detecta el `kind` (`front`, `back`, `fullstack`, `static` o `library`).

### 2. Un reinicio parcial `-restart` llega al límite `2/2`
- **Causa:** Behemoth limita a 2 reinicios parciales consecutivos para evitar bucles sobre estado corrupto.
- **Solución:**
  1. El tercer intento reinicia todo el programa y restablece el contador a `0/2`.
  2. Si quieres forzar la limpieza de inmediato, ejecuta `behemoth -fix`.
- **Verificación:** `.behemoth/work` se regenera limpio y arranca desde la prueba 01.

### 3. Procesos o puertos quedan ocupados tras una interrupción
- **Causa:** Un servidor de pruebas o room quedó vivo después de cerrar la terminal.
- **Solución:**
  1. Ejecuta `behemoth -stop` dentro del proyecto.
  2. Si aún hay artefactos temporales bloqueados, corre `behemoth -fix`.
- **Verificación:** El puerto local queda libre y el siguiente `-start` levanta la room sin error.

### 4. `behemoth -history` no muestra ejecuciones de otro repositorio
- **Causa:** Aislamiento deliberado por proyecto (`-history` nunca lee la carpeta global ni logs ajenos).
- **Solución:** Cambia al directorio del proyecto exacto cuyas ejecuciones deseas consultar y corre `behemoth -history show latest`.
- **Verificación:** Aparecen los IDs correspondientes a `.behemoth/logs/`.

### 5. Un perfil personalizado falla o quedó mal configurado
- **Causa:** Error de sintaxis o comando inexistente en `profiles.json`.
- **Solución:**
  1. Ubica el archivo con `behemoth -program profile path --json`.
  2. Revisa o edita con `behemoth -program profile edit <id> --remove-command <nombre>`.
  3. Para volver a cero de forma segura: `behemoth -program profile reset all`.
- **Verificación:** `behemoth -program profile list` muestra únicamente perfiles válidos (incluyendo `generic`).

### 6. `npm test` falla en `docs/` por archivo o script externo
- **Causa:** El test de contrato `7` prohíbe scripts/CSS externos (`http://` / `https://`), manejadores inline (`on*=`), enlaces rotos y extensiones fuera de `\.(html|css|js|svg|png|otf|woff2|md)$/i`.
- **Solución:**
  1. Elimina cualquier CDN o atributo `onclick=`/`oninput=` en `docs/*.html`.
  2. Asegura que cada `href`/`src` relativo exista dentro de `docs/`.
  3. Ejecuta `npm test`.
- **Verificación:** Salida `Resumen behemoth: 7 pruebas aprobadas.` (o el total vigente).

### 7. El escáner de malware o URLs marca un falso positivo / bloqueo
- **Causa:** Behemoth bloquea URLs con `user:pass@host`, punycode/IDN homógrafos, caracteres BiDi, IPs privadas y extensiones ejecutables en rutas públicas.
- **Solución:**
  1. Revisa el informe JSON/log exacto de la ejecución con `behemoth -history show latest`.
  2. Corrige la URL a `https://` limpio o elimina caracteres invisibles de control.
  3. Vuelve a ejecutar `behemoth -start`.
- **Verificación:** Dominios 06 (Ciberseguridad) y 07 (Phishing) en estado PASS.

### 8. Error de versión de Node al ejecutar `npm test`
- **Causa:** `tests/behemoth-contract.test.ts` requiere ejecución nativa de TypeScript o Node 22+.
- **Solución:** Verifica `node --version` y actualiza a Node 22 LTS o superior.
- **Verificación:** `npm test` finaliza sin errores de sintaxis.

### Checklist de autodiagnóstico (5 pasos)
1. ¿Ejecutaste `behemoth -stop` antes de reintentar tras un fallo?
2. ¿Revisaste el último log con `behemoth -history show latest`?
3. ¿Probaste `behemoth -program profile show generic` para descartar errores de perfil?
4. ¿Ejecutaste `npm test` si modificaste archivos del repositorio o de `docs/`?
5. ¿Corriste `behemoth -fix` para descartar estado temporal corrupto en `.behemoth/work`?

### Recuperación limpia sin perder logs
- `behemoth -fix` limpia `.behemoth/work`, detiene procesos y vuelve a ejecutar la suite, conservando tus logs previos en `.behemoth/logs/`.
- `behemoth -program profile reset all` restablece perfiles sin tocar tus repositorios.

---

## 6. Contacto oficial (únicos medios)

| Canal | Enlace / Dirección | Qué incluir |
| --- | --- | --- |
| **GitHub Issue** | <https://github.com/Lott-Campuzano/behemoth/issues/new> | Comando exacto, sistema operativo, versión (`20.12.2026`) y extracto de `behemoth -history show latest` |
| **Correo electrónico** | [lott-campuzano@proton.me](mailto:lott-campuzano@proton.me) | Asunto `[behemoth] ...` y pasos para reproducir (nunca envíes secretos ni tokens) |

---

Hecho con <3 por [Lott Campuzano](https://lott-campuzano.vercel.app/)
