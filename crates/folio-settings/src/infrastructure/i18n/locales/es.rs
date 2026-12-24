//! Baseline Spanish (`es`) locale catalog.

use super::super::{InMemoryCatalog, LocaleId};
use super::keys;

/// Returns the baseline Spanish (`es`) catalog.
// Static locale catalog table; kept flat for readability.
#[expect(clippy::too_many_lines)]
#[must_use]
pub fn spanish() -> InMemoryCatalog {
    InMemoryCatalog::new(LocaleId::from_static("es"))
        .with_message(keys::APP_NAME, "Folio")
        .with_plural(
            keys::DIAGNOSTICS_SUMMARY,
            "Se encontró {count} problema",
            "Se encontraron {count} problemas",
        )
        .with_message(
            keys::VALIDATOR_BROKEN_LINK,
            "Enlace interno roto hacia '{target}'",
        )
        .with_message(
            keys::VALIDATOR_MISSING_ASSET,
            "No se encontró el recurso referenciado '{path}'",
        )
        .with_message(
            keys::ENGINE_COMPILE_FAILED,
            "Error al compilar con {engine}: {reason}",
        )
        .with_message(keys::SHELL_EXPLORER_TITLE, "Explorador")
        .with_message(keys::SHELL_EXPLORER_EMPTY, "Ninguna carpeta abierta")
        .with_message(keys::SHELL_EMPTY_TITLE, "Abre un espacio de documentación")
        .with_message(
            keys::SHELL_EMPTY_DESCRIPTION,
            "Redacta, estructura, valida y versiona documentación técnica con rigor de código.",
        )
        .with_message(keys::SHELL_ACTION_OPEN_FOLDER, "Abrir carpeta…")
        .with_message(
            keys::SHELL_ACTION_TOGGLE_SIDEBAR,
            "Mostrar u ocultar barra lateral",
        )
        .with_message(keys::SHELL_ACTION_TOGGLE_THEME, "Cambiar tema")
        .with_message(keys::SHELL_THEME_DARK, "Oscuro")
        .with_message(keys::SHELL_THEME_LIGHT, "Claro")
        .with_message(keys::SHELL_ACTION_SWITCH_LOCALE, "Idioma")
        .with_message(keys::SHELL_STATUS_NO_BRANCH, "Sin repositorio")
        .with_message(keys::SHELL_STATUS_READY, "Listo")
        .with_message(
            keys::EXPLORER_NO_DOCUMENTS,
            "No se encontraron documentos compatibles",
        )
        .with_message(keys::EDITOR_ACTION_SAVE, "Guardar")
        .with_message(keys::EDITOR_ACTION_SPLIT_RIGHT, "Dividir a la derecha")
        .with_message(keys::EDITOR_ACTION_SPLIT_DOWN, "Dividir abajo")
        .with_message(
            keys::EDITOR_ACTION_OPEN_PREVIEW_TAB,
            "Abrir pestaña de vista previa",
        )
        .with_message(keys::PREVIEW_TAB_TITLE, "Vista previa: {name}")
        .with_message(keys::EDITOR_UNSAVED, "Sin guardar")
        .with_message(keys::EDITOR_SAVED, "Guardado")
        .with_message(
            keys::EDITOR_NO_FILE_OPEN,
            "Selecciona un documento para editar",
        )
        .with_message(
            keys::EDITOR_SELECT_FILE_HINT,
            "Elige un archivo en la barra lateral Explorador para abrirlo aquí.",
        )
        .with_message(
            keys::EDITOR_SAVE_FAILED,
            "No se pudo guardar el archivo: {reason}",
        )
        .with_message(keys::PREVIEW_TITLE, "Vista previa")
        .with_message(
            keys::PREVIEW_ACTION_TOGGLE,
            "Mostrar u ocultar vista previa",
        )
        .with_message(keys::PREVIEW_COMPILING, "Compilando…")
        .with_message(keys::PREVIEW_EMPTY, "Sin vista previa disponible")
        .with_message(
            keys::PREVIEW_UNSUPPORTED,
            "La vista previa aún no está disponible para este formato.",
        )
        .with_message(keys::DIAGNOSTICS_TITLE, "Diagnósticos")
        .with_message(keys::DIAGNOSTICS_EMPTY, "No se detectaron problemas")
        .with_message(
            keys::DIAGNOSTICS_ACTION_TOGGLE,
            "Mostrar u ocultar diagnósticos",
        )
        .with_message(keys::COMMAND_PALETTE_PLACEHOLDER, "Escribe un comando…")
        .with_message(keys::COMMAND_PALETTE_OPEN, "Comandos")
        .with_message(keys::COMMAND_PALETTE_EMPTY, "No hay comandos que coincidan")
        .with_message(keys::GIT_TITLE, "Control de código")
        .with_message(keys::GIT_CLEAN, "Árbol de trabajo limpio")
        .with_message(keys::GIT_ACTION_REFRESH, "Actualizar estado")
        .with_message(keys::GIT_ACTION_STAGE, "Preparar archivo")
        .with_message(keys::GIT_ACTION_UNSTAGE, "Quitar de preparados")
        .with_message(keys::GIT_ACTION_COMMIT, "Confirmar")
        .with_message(
            keys::GIT_ACTION_TOGGLE_VIEW,
            "Mostrar u ocultar control de código",
        )
        .with_message(keys::GIT_COMMIT_PLACEHOLDER, "Mensaje de commit…")
        .with_message(keys::GIT_SECTION_STAGED, "Preparados")
        .with_message(keys::GIT_SECTION_CHANGES, "Cambios")
        .with_message(keys::GIT_DIFF_EMPTY, "Sin vista previa de diferencias")
        .with_message(keys::SETTINGS_TITLE, "Ajustes")
        .with_message(keys::SETTINGS_CAT_GENERAL, "General")
        .with_message(keys::SETTINGS_CAT_EDITOR, "Editor")
        .with_message(keys::SETTINGS_CAT_PREVIEW, "Vista previa")
        .with_message(keys::SETTINGS_CAT_ANALYZER, "Analizador")
        .with_message(keys::SETTINGS_CAT_GIT, "Git")
        .with_message(keys::SETTINGS_EDITOR_SOFT_WRAP, "Ajustar líneas largas")
        .with_message(keys::SETTINGS_EDITOR_AUTO_SAVE, "Autoguardado")
        .with_message(keys::SETTINGS_EDITOR_AUTO_SAVE_OFF, "Desactivado")
        .with_message(
            keys::SETTINGS_EDITOR_AUTO_SAVE_AFTER_DELAY,
            "Tras una pausa",
        )
        .with_message(
            keys::SETTINGS_EDITOR_AUTO_SAVE_ON_FOCUS_CHANGE,
            "Al cambiar de pestaña",
        )
        .with_message(
            keys::SETTINGS_EDITOR_AUTO_SAVE_ON_WINDOW_CHANGE,
            "Al cambiar de ventana",
        )
        .with_message(
            keys::SETTINGS_EDITOR_AUTO_SAVE_DELAY,
            "Retardo de autoguardado",
        )
        .with_message(
            keys::SETTINGS_PREVIEW_OPEN_DEFAULT,
            "Mostrar vista previa dividida por defecto",
        )
        .with_message(
            keys::SETTINGS_PREVIEW_AUTO_COMPILE,
            "Compilar automáticamente al editar",
        )
        .with_message(keys::SETTINGS_ANALYZER_BROKEN_LINK, "Validar enlaces rotos")
        .with_message(
            keys::SETTINGS_ANALYZER_MISSING_ASSET,
            "Validar recursos faltantes",
        )
        .with_message(
            keys::SETTINGS_GIT_TREE_BADGES,
            "Mostrar badges de Git en el Explorador",
        )
        .with_message(
            keys::SETTINGS_GIT_AUTO_REFRESH,
            "Actualizar estado Git al guardar",
        )
        .with_message(keys::SETTINGS_CAT_TERMINAL, "Terminal")
        .with_message(
            keys::SETTINGS_PREVIEW_SYNC_SCROLL,
            "Sincronizar scroll entre editor y preview",
        )
        .with_message(
            keys::SETTINGS_PREVIEW_TYPST_BLOCKS,
            "Renderizar bloques {=typst} en Markdown",
        )
        .with_message(
            keys::SETTINGS_PREVIEW_HTML_BLOCKS,
            "Renderizar bloques {=html} en Markdown",
        )
        .with_message(
            keys::SETTINGS_PREVIEW_REMOTE_IMAGES,
            "Descargar imágenes remotas en Markdown",
        )
        .with_message(
            keys::SETTINGS_PREVIEW_STRIP_PANDOC_ATTRS,
            "Ocultar atributos Pandoc ({width=...})",
        )
        .with_message(keys::SETTINGS_PREVIEW_MODE, "Modo de vista previa")
        .with_message(
            keys::SETTINGS_PREVIEW_MODE_FOLLOW_FOCUS,
            "Seguir al panel activo",
        )
        .with_message(
            keys::SETTINGS_PREVIEW_MODE_INDEPENDENT_TABS,
            "Pestañas independientes",
        )
        .with_message(keys::SETTINGS_PREVIEW_DEBOUNCE, "Retraso de compilación")
        .with_message(
            keys::SETTINGS_ANALYZER_FORMAT_MISMATCH,
            "Avisar sobre sintaxis mezclada Markdown/Typst",
        )
        .with_message(
            keys::SETTINGS_ANALYZER_UNCLOSED_BLOCK,
            "Avisar sobre bloques o divs sin cerrar",
        )
        .with_message(
            keys::SETTINGS_ANALYZER_NON_PORTABLE_PATH,
            "Avisar sobre rutas con '\\' no portables",
        )
        .with_message(
            keys::SETTINGS_GIT_REMOTE_AVATARS,
            "Descargar avatares remotos (GitHub/Gravatar)",
        )
        .with_message(
            keys::SETTINGS_GIT_DEFAULT_DIFF_MODE,
            "Diseño de diff por defecto",
        )
        .with_message(
            keys::SETTINGS_GIT_LARGE_PATCH_LIMIT,
            "Límite automático para diffs grandes",
        )
        .with_message(
            keys::SETTINGS_TERMINAL_MAX_LINES,
            "Máx. líneas de salida por comando",
        )
        .with_message(
            keys::SETTINGS_TERMINAL_MAX_ENTRIES,
            "Máx. entradas en historial",
        )
        .with_message(keys::MENU_OPEN_SETTINGS_FILE, "Abrir settings.toml")
        .with_message(keys::MENU_QUIT, "Salir de Folio")
        .with_message(keys::PROJECT_NEW_TITLE, "Nuevo proyecto")
        .with_message(keys::PROJECT_NEW_NAME, "Nombre del proyecto")
        .with_message(keys::PROJECT_NEW_NAME_PLACEHOLDER, "mi-proyecto-docs")
        .with_message(keys::PROJECT_NEW_LOCATION, "Ubicación")
        .with_message(keys::PROJECT_NEW_BROWSE, "Examinar…")
        .with_message(keys::PROJECT_NEW_TEMPLATE, "Plantilla")
        .with_message(keys::PROJECT_NEW_PREVIEW, "Vista previa de estructura")
        .with_message(keys::PROJECT_NEW_INIT_GIT, "Inicializar repositorio Git")
        .with_message(keys::PROJECT_NEW_CREATE, "Crear proyecto")
        .with_message(keys::PROJECT_NEW_CANCEL, "Cancelar")
        .with_message(keys::GIT_TAB_CHANGES, "Cambios")
        .with_message(keys::GIT_TAB_HISTORY, "Historial")
        .with_message(keys::GIT_TAB_GRAPH, "Árbol")
        .with_message(keys::GIT_HISTORY_EMPTY, "Aún no hay commits")
        .with_message(keys::GIT_COMMIT_FILES, "Archivos modificados")
        .with_message(keys::GIT_COMMIT_ALL_FILES, "Todos")
        .with_message(keys::GIT_COMMIT_COPY_HASH, "Copiar hash completo")
        .with_message(keys::GIT_DIFF_MODE_UNIFIED, "Unificado")
        .with_message(keys::GIT_DIFF_MODE_SPLIT, "Dividido")
        .with_message(keys::GIT_DIFF_LOADING, "Cargando diff…")
        .with_message(
            keys::GIT_DIFF_LARGE_WARNING,
            "Diff grande ({size}) — omitido por rendimiento",
        )
        .with_message(keys::GIT_DIFF_LOAD_ANYWAY, "Cargar diff")
        .with_message(keys::TERMINAL_TITLE, "Terminal")
        .with_message(keys::TERMINAL_PLACEHOLDER, "Ejecuta un comando…")
        .with_message(keys::TERMINAL_ACTION_TOGGLE, "Mostrar/ocultar terminal")
        .with_message(keys::TERMINAL_ACTION_CLEAR, "Limpiar terminal")
        .with_message(keys::TERMINAL_ACTION_STOP, "Detener comando")
        .with_message(
            keys::TERMINAL_EMPTY,
            "Escribe un comando abajo y pulsa Enter.",
        )
        .with_message(keys::TERMINAL_RUNNING, "Ejecutando…")
        .with_message(
            keys::VALIDATOR_TYPST_IN_MARKDOWN,
            "Directiva Typst suelta en Markdown; usa .typ o envuélvela en ```{=typst}",
        )
        .with_message(
            keys::VALIDATOR_MARKDOWN_IN_TYPST,
            "Sintaxis Markdown en archivo .typ; usa sintaxis nativa de Typst",
        )
        .with_message(
            keys::VALIDATOR_UNCLOSED_BLOCK,
            "Bloque '{block}' sin cerrar",
        )
        .with_message(
            keys::VALIDATOR_NON_PORTABLE_PATH,
            "Barra invertida no portable en '{path}'; usa '/'",
        )
        .with_message(keys::GIT_BRANCH_PLACEHOLDER, "Cambiar o crear rama…")
        .with_message(keys::GIT_BRANCH_CREATE, "Crear rama '{name}'")
        .with_message(keys::GIT_BRANCH_EMPTY, "No hay ramas que coincidan")
        .with_message(keys::GIT_BRANCH_SWITCH, "Cambiar de rama")
        .with_message(keys::SEARCH_TITLE, "Buscar")
        .with_message(keys::SEARCH_PLACEHOLDER, "Buscar en los archivos…")
        .with_message(keys::SEARCH_EMPTY, "Escribe para buscar en el proyecto")
        .with_message(keys::SEARCH_NO_RESULTS, "Sin coincidencias")
        .with_message(keys::EDITOR_FIND_PLACEHOLDER, "Buscar en el archivo…")
        .with_message(keys::EDITOR_FIND_TOOLTIP, "Buscar en el archivo")
        .with_message(
            keys::GIT_DIFF_WORKING_TREE,
            "Cambios en el árbol de trabajo",
        )
        .with_message(keys::GIT_DIFF_STAGED, "Cambios preparados")
        .with_message(keys::PDF_STUDIO_TITLE, "Estudio PDF")
        .with_message(keys::PDF_ACTION_OPEN, "Exportar PDF…")
        .with_message(keys::PDF_ACTION_EXPORT, "Exportar PDF…")
        .with_message(keys::PDF_FILES_HEADING, "Orden de documentos")
        .with_message(keys::PDF_LAYOUT_HEADING, "Diseño de página")
        .with_message(keys::PDF_OPTION_PAPER, "Tamaño de hoja")
        .with_message(keys::PDF_OPTION_ORIENTATION, "Orientación")
        .with_message(keys::PDF_OPTION_MARGINS, "Márgenes")
        .with_message(
            keys::PDF_OPTION_PAGE_BREAK,
            "Salto de página entre archivos",
        )
        .with_message(keys::PDF_OPTION_PAGE_NUMBERS, "Numeración de páginas")
        .with_message(keys::PDF_OPTION_TOC, "Tabla de contenido")
        .with_message(
            keys::PDF_EMPTY_SELECTION,
            "Selecciona al menos un documento a la izquierda para previsualizar las hojas.",
        )
        .with_message(keys::PDF_PAGE_COUNTER, "Página {current} de {total}")
        .with_message(keys::PDF_EXPORT_SUCCESS, "PDF exportado en {path}")
        .with_message(keys::PDF_OPTION_FONT_FAMILY, "Fuente")
        .with_message(keys::PDF_OPTION_FONT_SIZE, "Tamaño de letra")
        .with_message(
            keys::SETTINGS_PREVIEW_FONT_FAMILY,
            "Fuente del renderizador",
        )
        .with_message(keys::SETTINGS_PREVIEW_FONT_SIZE, "Tamaño del renderizador")
        .with_message(keys::FONT_DEFAULT_OPTION, "Por defecto")
        .with_message(keys::PDF_ENGINE_LABEL, "Motor")
        .with_message(
            keys::PDF_NO_TYPST_FILES,
            "Typst compila archivos .typ. Los archivos Markdown (.md) son para lectura y vista previa en vivo.",
        )
        .with_message(keys::PDF_ACTION_CREATE_MAIN_TYP, "Crear main.typ")
        .with_message(keys::PDF_SECTION_PAGE, "Página")
        .with_message(keys::PDF_SECTION_TYPOGRAPHY, "Tipografía")
        .with_message(keys::PDF_SECTION_COLORS, "Colores")
        .with_message(keys::PDF_SECTION_DESIGN, "Diseño y bloques")
        .with_message(keys::PDF_OPTION_LEADING, "Interlineado")
        .with_message(keys::PDF_OPTION_JUSTIFY, "Texto justificado")
        .with_message(keys::PDF_OPTION_ACCENT_COLOR, "Acento")
        .with_message(keys::PDF_OPTION_TEXT_COLOR, "Texto base")
        .with_message(keys::PDF_OPTION_HEADING_STYLE, "Títulos")
        .with_message(keys::PDF_OPTION_CALLOUT_STYLE, "Cuadros")
        .with_message(keys::PDF_OPTION_HEADER, "Encabezado")
        .with_message(keys::PDF_COLOR_SWATCHES, "Paleta")
        .with_message(keys::AGENT_PANEL_TITLE, "Agente")
        .with_message(keys::AGENT_NEW_THREAD, "Nuevo hilo")
        .with_message(
            keys::AGENT_PROMPT_PLACEHOLDER,
            "Pregunta al agente o escribe @ para adjuntar archivos…",
        )
        .with_message(keys::AGENT_SEND, "Enviar")
        .with_message(keys::AGENT_RESTORE_CHECKPOINT, "Restaurar checkpoint")
        .with_message(
            keys::AGENT_MIGRATION_BANNER,
            "Este proyecto aún no sigue la estructura Docs-as-Code de Folio.",
        )
        .with_message(keys::AGENT_MIGRATION_CTA, "Migrar con Agente")
        .with_message(keys::SETTINGS_CAT_AGENT, "Agente")
        .with_message(keys::SETTINGS_AGENT_PROVIDER, "Proveedor")
        .with_message(
            keys::SETTINGS_EDITOR_EDIT_PREDICTION,
            "Predicción de edición con IA (Tab para aceptar)",
        )
        .with_message(
            keys::SETTINGS_EDITOR_EDIT_PREDICTION_PROVIDER,
            "Proveedor de predicción",
        )
        .with_message(
            keys::SETTINGS_EDITOR_EDIT_PREDICTION_DELAY,
            "Retardo de predicción",
        )
        .with_message(keys::ONBOARDING_SPLASH_PREPARING, "Preparando tu entorno…")
        .with_message(keys::ONBOARDING_WELCOME_TITLE, "Bienvenido a Folio")
        .with_message(
            keys::ONBOARDING_WELCOME_SUBTITLE,
            "Configuración Docs-as-Code",
        )
        .with_message(keys::ONBOARDING_SKIP, "Omitir configuración")
        .with_message(keys::ONBOARDING_STEP_COUNTER, "Paso {current} de {total}")
        .with_message(keys::ONBOARDING_BACK, "Atrás")
        .with_message(keys::ONBOARDING_NEXT, "Siguiente")
        .with_message(keys::ONBOARDING_FINISH, "Finalizar y empezar")
        .with_message(keys::ONBOARDING_STEP1_TITLE, "Idioma y Tema")
        .with_message(keys::ONBOARDING_STEP1_SUBTITLE, "Elige idioma y apariencia")
        .with_message(keys::ONBOARDING_STEP2_TITLE, "Motores")
        .with_message(
            keys::ONBOARDING_STEP2_SUBTITLE,
            "Compilación y exportación PDF",
        )
        .with_message(keys::ONBOARDING_STEP3_TITLE, "Agentes ACP e IA")
        .with_message(
            keys::ONBOARDING_STEP3_SUBTITLE,
            "Registro ACP y predicción",
        )
        .with_message(keys::ONBOARDING_STEP4_TITLE, "Comenzar")
        .with_message(keys::ONBOARDING_STEP4_SUBTITLE, "Crea o abre un proyecto")
        .with_message(keys::ONBOARDING_SECTION_LANGUAGE, "Idioma")
        .with_message(keys::ONBOARDING_LANG_LABEL, "Idioma de la interfaz")
        .with_message(
            keys::ONBOARDING_LANG_DESC,
            "Selecciona el idioma principal de menús, paneles y configuración.",
        )
        .with_message(keys::ONBOARDING_SECTION_APPEARANCE, "Apariencia y Tema")
        .with_message(keys::ONBOARDING_THEME_MODE_LABEL, "Modo de tema")
        .with_message(
            keys::ONBOARDING_THEME_MODE_DESC,
            "Cambia rápidamente entre modo oscuro y claro o elige un tema debajo.",
        )
        .with_message(keys::ONBOARDING_THEME_DARK, "Oscuro")
        .with_message(keys::ONBOARDING_THEME_LIGHT, "Claro")
        .with_message(
            keys::ONBOARDING_SECTION_THEME_CATALOG,
            "Instalar Nuevos Temas (zed.dev)",
        )
        .with_message(keys::ONBOARDING_SECTION_ENGINES, "Motores de Documentos")
        .with_message(
            keys::ONBOARDING_ENGINES_DESC,
            "Instala o gestiona los motores que usarás para compilar PDF y previsualizaciones en tiempo real.",
        )
        .with_message(
            keys::ONBOARDING_SECTION_ASSISTANCE,
            "Asistencia de Edición y Guardado",
        )
        .with_message(keys::ONBOARDING_PRED_LABEL, "Predicción de Edición (Tab)")
        .with_message(
            keys::ONBOARDING_PRED_DESC,
            "Sugerencias inline mientras escribes (configura proveedor u Ollama en Ajustes)",
        )
        .with_message(keys::ONBOARDING_AUTOSAVE_LABEL, "Autoguardado en tiempo real")
        .with_message(
            keys::ONBOARDING_AUTOSAVE_DESC,
            "Mantiene sincronizado el disco para Estudio PDF y vista previa",
        )
        .with_message(
            keys::ONBOARDING_SECTION_ACP,
            "Registro Oficial de Agentes ACP",
        )
        .with_message(keys::ONBOARDING_TOGGLE_ON, "Activado")
        .with_message(keys::ONBOARDING_TOGGLE_OFF, "Desactivado")
        .with_message(keys::ONBOARDING_SECTION_READY, "Todo listo para empezar")
        .with_message(keys::ONBOARDING_STAT_LANGUAGE, "Idioma")
        .with_message(keys::ONBOARDING_STAT_THEME, "Tema")
        .with_message(keys::ONBOARDING_STAT_ENGINES, "Motores")
        .with_message(keys::ONBOARDING_STAT_ACP, "Agentes ACP")
        .with_message(keys::ONBOARDING_NEW_PROJECT_TITLE, "Nuevo Proyecto")
        .with_message(
            keys::ONBOARDING_NEW_PROJECT_DESC,
            "Crea un documento académico, tesis o reporte con plantillas y presets.",
        )
        .with_message(keys::ONBOARDING_OPEN_FOLDER_TITLE, "Abrir Carpeta")
        .with_message(
            keys::ONBOARDING_OPEN_FOLDER_DESC,
            "Abre un repositorio o carpeta de documentos existente.",
        )
        .with_message(keys::HOME_NAV_PROJECTS, "Proyectos")
        .with_message(keys::HOME_NAV_STYLES, "Estilos")
        .with_message(keys::HOME_NAV_AGENTS, "Agentes y modelos")
        .with_message(keys::HOME_NAV_WHATS_NEW, "Novedades")
        .with_message(keys::HOME_NAV_SETTINGS, "Configuración")
        .with_message(keys::HOME_HERO_TITLE, "¿Qué vas a escribir?")
        .with_message(
            keys::HOME_HERO_SUBTITLE,
            "Cuéntale la idea a tu agente o empieza con un formato listo.",
        )
        .with_message(
            keys::HOME_COMPOSER_PLACEHOLDER,
            "Describe el documento que necesitas",
        )
        .with_message(keys::HOME_QUICK_OPEN_FOLDER, "Abrir una carpeta")
        .with_message(
            keys::HOME_QUICK_OPEN_FOLDER_DESC,
            "Continúa un proyecto que ya tienes en tu computadora",
        )
        .with_message(keys::HOME_QUICK_NEW_PROJECT, "Nuevo proyecto personalizado")
        .with_message(
            keys::HOME_QUICK_NEW_PROJECT_DESC,
            "Elige formato, idioma y estructura de capítulos",
        )
        .with_message(
            keys::HOME_TYPST_INCLUDED,
            "Folio ya trae el motor Typst. No necesitas TeX Live, Docker ni Poppler.",
        )
        .with_message(keys::HOME_PROJECTS_EMPTY, "Aún no hay proyectos recientes")
}
