### FemtoChess Web's texts in Spanish, one line each. `node tools/web/locales.mjs` makes the
### page's modules from them, with those it takes from the device's own texts (crates/i18n).

## Words used on many views
previous-move = Jugada anterior
next-move = Jugada siguiente
toggle-favourite = Añadir o quitar de favoritos
test-voice = Probar la voz
starting-position = Posición inicial
chessboard = Tablero de ajedrez
empty-square = Casilla vacía

back = Atrás
next = Siguiente
edit = Editar
delete = Eliminar
save = Guardar
save-a-copy = Guardar una copia
search = Buscar
select = Seleccionar
import = Importar
download = Descargar
preview = Vista previa
unavailable = No disponible
this-browser = Este navegador
on-device = En el dispositivo
changes-saved = Guardado
try-again = Reintentar
invalid-request = Archivo o solicitud no válidos
wins-draws-losses = Victorias / tablas / derrotas
evaluation-for-white = Evaluación para blancas
opening = Apertura
position = Posición
side = Color
player = Jugador
game-over = Partida terminada
invalid-position = Posición no válida
board-busy = Espera a que el tablero esté libre
occupancy-only = Solo se detectan las casillas ocupadas. Comprueba piezas y colores.
physical-board = Tablero físico
board-disconnected = Tablero desconectado
keyboard-use = Jugar con teclado
keyboard-confirm = ¿Introducir aquí las jugadas e ignorar las del tablero físico?
keyboard-active = Teclado activo
keyboard-notation = Jugada · Nf3 o g1f3
keyboard-play = Jugar
keyboard-return = Volver al tablero
keyboard-handover = La posición debe coincidir. ¿Volver al tablero?
keyboard-mismatch = Coloca las piezas como en la pantalla e inténtalo de nuevo.
keyboard-illegal = Jugada ilegal. Usa SAN o coordenadas.
calibrate-certabo = Certabo está reconociendo las piezas. Colócalas en la posición inicial. Si tienes damas adicionales, ponlas en d3 y d6.
show-solution = Mostrar solución
no-games = Sin partidas
random = Aleatorio

## Navigation
confirm-on-device = Confirma en el dispositivo
local-engine = Motor local
use-engine = Usar
refresh-connections = Actualizar conexiones

games = Partidas
analyse = Análisis
train = Entrenamiento
vintage = Vintage
duel = Torneo Vintage
duel-guest = Solo cuenta el tiempo de reflexión. El progreso del invitado se pierde al salir.
duel-points = Puntos
duel-openings = Introduce hasta tres aperturas, una por línea en notación algebraica inglesa. Deja el campo vacío para jugar desde el diagrama. Cada apertura se repite con colores invertidos. La comparación usa la primera línea.
duel-clock = Solo cuenta el tiempo de reflexión. Al salir se pausa el encuentro. El progreso se guarda en este navegador para este jugador.
duel-flag = Derrota por tiempo
duel-resigns = Abandono
duel-limit = Tablas por límite de jugadas
vintage-failure = Un motor Vintage no pudo calcular una respuesta legal. No se asignaron puntos.
duel-discard = ¿Eliminar el torneo y sus partidas guardadas?
duel-changed = Otra pestaña ha cambiado este torneo. Ábrelo de nuevo.
results = Resultados

## Pairing and the connection

connect = Conectar
enter-pin = Introduce el PIN de Ajustes › FemtoChess Web.
connected = Conectado
access-ended = El tablero ya no reconoce este navegador. Vuelve a vincularlo.
reader-title = Claves de API de solo lectura
reader-warning = Usa una red local de confianza. HTTP no está cifrado. Cada clave es válida hasta que la revoques o desactives FemtoChess Web.
reader-library = Partidas guardadas (PGN)
reader-progress = Progreso del jugador
reader-catalogue = Catálogo Vintage
reader-grant = Crear clave
reader-revoke = Revocar clave
reader-secret = Copia la clave en tu aplicación. Solo se muestra una vez.
wrong-pin = PIN incorrecto o caducado
board-unreachable = El tablero no responde
request-refused = El tablero no puede hacerlo ahora
no-answer = El tablero está ocupado. Inténtalo de nuevo.
page-outdated = Esta página no corresponde al tablero. Recárgala.
online-game = No durante una partida en línea
phone-in-use = Una aplicación del teléfono usa el tablero
interrupted-game = Una partida interrumpida espera tu respuesta en el dispositivo
game-changed = La partida ha cambiado mientras tanto. Inténtalo de nuevo.
game-paused = Reanuda primero la partida
game-in-progress = Termina primero la partida
not-on-this-device = Este dispositivo no permite esto
choice-gone = Esta opción ya no se ofrece. Vuelve a abrir la página.
missing-part = Falta un motor, una voz o un libro en la tarjeta
transfer-interrupted = La transferencia se ha interrumpido
no-card = No hay tarjeta en el dispositivo
card-failed = No se puede leer o escribir la tarjeta

## The live game

live-game = Partida en vivo
phase-waiting = Coloca las piezas
phase-turn = Tu turno
phase-thinking = Pensando
phase-move = Movimiento
pause = Pausa
resume = Reanudar
take-back = Deshacer
move-now = Mover ahora
switch-sides = Cambiar lado
flip = Girar
clock = Reloj
scoresheet = Planilla
spectator-link = Enlace de espectador
invite-player = Invitar a un jugador
invite-colour = Color del invitado
invite-scope = Cualquier persona con el enlace en la red local puede jugar con este color hasta el fin de la invitación. Compártelo en privado.
invite-link = Enlace del jugador
invite-wait = Esperando al tablero
invite-stop = Finalizar invitación
invite-confirm = ¿Terminar la partida y desactivar el enlace del jugador?
invite-ended = La invitación ha terminado.
broadcast-warning = Quien tenga el enlace verá nombres y jugadas. La partida seguirá en Lichess al detener la emisión.
broadcast-delay = Retardo (segundos)
broadcast-scope = Permitir editar estudios en Lichess
broadcast-request = Solicitar emisión
broadcast-starting = Creando emisión…
broadcast-failed = Error de emisión. Consulta el dispositivo.
invalid-broadcast = Usa de 3 a 80 caracteres por nombre y un retardo de 0 a 3600 segundos.
club = Panel del club
club-table = Mesa
club-project = Proyección / OBS
club-add = Añadir enlace
club-info = Solo lectura. Un enlace de espectador por mesa. Pulsa Esc o toca la proyección para volver.
club-invalid = Introduce un enlace de espectador local.
club-duplicate = Esta mesa ya figura en la lista.
club-limit = Quita una mesa para añadir otra.
replay = Reproducir
replace-game = ¿Sustituir la partida actual?

## A new game

opponent = Rival
level = Nivel
module = Módulo
auto = Auto
time-control = Ritmo
tutor = Tutor
mistakes = Errores
book = Libro
book-choice = Jugada del libro
book-weighted = Sorteo ponderado
book-highest = Mayor peso
book-minimum = Porcentaje mínimo
book-moves = Última jugada del libro (blancas y negras)
book-unlimited = Sin límite
book-scope = Maia y las máquinas clásicas usan sus propias aperturas. Si ninguna jugada cumple los requisitos, el motor calcula.
off = Desactivado
start = Empezar
duplicate = Duplicar
save-on-device = Guardar en el dispositivo
profiles = Perfiles
name-already-used = Nombre en uso
invalid-profile-name = Nombre no válido (máx. 24 caracteres)
profiles-changed = Los perfiles han cambiado. Vuelve a abrir Nueva partida.
too-many-profiles = El dispositivo no puede guardar más perfiles

## The library of games

collection = Colección
tags = Etiquetas
event = Evento
date = Fecha
place = Lugar
round = Ronda
main-line = Línea principal
files = Archivos
file-not-found = Este archivo ya no está en la tarjeta
file-too-large = Este archivo está vacío o es demasiado grande
file-exists = La tarjeta ya tiene un archivo con ese nombre
invalid-file-name = La tarjeta no admite este nombre de archivo
invalid-games = No se puede leer una partida de este archivo
choose-a-file = Elige un archivo o pega una partida

## Lichess

destination = Destino
lichess-link = Enlace público a partida, estudio o capítulo
lichess-link-invalid = Enlace de Lichess no válido
lichess-private = Privado o no disponible en Lichess
lichess-too-long = Límite de importación de Lichess superado
lichess-busy = Lichess está ocupado. Espera antes de volver a intentarlo.
lichess-unreachable = No se puede conectar a Lichess
no-moves = Sin jugadas
games-only = Solo partidas
not-a-repertoire = Repertorio no compatible. Prueba Partidas.
chapter = Capítulo

## A replayed game and its analysis

end = Fin
play-from-here = Jugar desde aquí
move-time = Tiempo de jugada
guess-move = Adivina la siguiente jugada
guess-notation = Jugada · Nf3 o g1f3
guess-other = Jugada legal. Se jugó otra.
guess-illegal = Jugada ilegal en esta posición.
guess-piece = Mano y cerebro · Mostrar la pieza
mark-diagram = Anotar y compartir
lesson-title = Diagrama compartido
lesson-share = Compartir diagrama
lesson-stop = Dejar de compartir
lesson-audience = Quien tenga el enlace de espectador podrá ver la posición y sus marcas durante dos minutos. Vuelve a compartirla para actualizarla.
lesson-shared = Diagrama compartido.
lesson-stopped = Diagrama retirado.
mark-example = Casilla o flecha · e4 o e2e4
mark-toggle = Añadir o quitar
analyse-game = Analizar partida
cancel-analysis = Cancelar análisis
resume-analysis = Reanudar análisis
analysis-stopped = Análisis detenido
analysis-complete = Análisis completado
analysing = Analizando…
turning-points = Momentos clave
alternative = Alternativa
analysis-too-long = Análisis limitado a 512 medias jugadas
no-analysis-engine = El motor de análisis no está en la tarjeta
analysis-ended = El tablero ha terminado este análisis
invalid-moves = Estas jugadas no se pueden reproducir
add-to-training = Añadir al entrenamiento

## The position editor

setup = Colocar piezas
live = En vivo
copy-fen = Copiar FEN
fen-copied = FEN copiada
copy-fen-by-hand = Copia la FEN seleccionada.
import-fen-first = Importa primero la FEN.
finish-editing = Pulsa Jugar para terminar.
clear-board = Vaciar tablero
photo-import = Importar diagrama
photo-local = PNG o JPEG de hasta 12 MiB. La foto se queda en el navegador.
photo-invalid = Elige una imagen PNG o JPEG legible.
photo-size = Al menos 96 píxeles por lado y hasta 24 megapíxeles.
photo-frame = Usa el tablero entero o indica las cuatro esquinas en sentido horario desde la superior izquierda
photo-corners = Comprueba las esquinas y su orden.
photo-reset = Restablecer esquinas
photo-check = Confirmar casilla
photo-review = Comprueba las piezas y la orientación. Ajusta el turno y los derechos de enroque en el editor.
photo-edit = Abrir editor
en-passant = Al paso
guide-placement = Guiar colocación
pause-to-set-up = ¿Pausar la partida para colocar las piezas?
board-matches = Colocación correcta
explore-variations = Explorar variantes
save-as-puzzle = Guardar como problema
analyse-on-device = Analizar en el dispositivo

## Variations

pause-to-explore = ¿Pausar la partida para explorar variantes?
return-to-game = Volver a la partida
arrows = Flechas
clear-arrows = Borrar flechas
no-analysis-available = Análisis no disponible
variation-limit-reached = Límite de variantes alcanzado
compare-moves = Comparar jugadas
compare-engines = Comparar motores
engine-sharing = Elige los ordenadores vinculados que recibirán la posición y las jugadas. Analizan por turnos.
engine-pair = Vincula otro ordenador en los ajustes del dispositivo para comparar motores.
engine-arrow = Mostrar esta variante en el tablero
engine-queued = En cola
maia-elo = Elo de Maia
played-games = Partidas jugadas
all-ratings = Todos los niveles
same-elo-band = Mismo rango Elo
move = Jugada
played = Jugada
outside-the-selection = Fuera de la selección

## The player's own openings

my-games = Mis partidas
personal-opening-explorer = Mis aperturas
opening-tree = Árbol de aperturas
first-departure = Primera desviación
small-sample = Muestra pequeña
top-eight-moves = Las ocho jugadas más frecuentes
index-limit-reached = Límite de índice alcanzado
skipped = Omitidas
leave-exploration = ¿Salir de la exploración y reanudar la partida?
search-by-player = Buscar por jugador

## The repertoire editor

new-repertoire = Nuevo repertorio
edit-repertoire = Editar repertorio
add-a-branch = Juega para añadir una variante
make-main-line = Hacer línea principal
missing-replies = Respuestas pendientes
comment = Comentario
discard-changes = ¿Descartar cambios?
update-repertoire = ¿Actualizar este repertorio?
delete-moves = ¿Eliminar esta jugada y sus continuaciones?
start-on-board = ¿Entrenar en el tablero?
follow-the-board = Sigue la pantalla del tablero
repertoire-changed = No se pudo actualizar. Recarga o guarda una copia.
unsupported-start = Posición inicial no admitida
repertoire-too-long = Repertorio demasiado largo
invalid-comment = Comentario no válido
play-a-move-first = Juega primero una jugada
duplicate-variation = Variante duplicada

## Training

new-player = Nuevo jugador
to-review = Por repasar
solved = Resueltos
correct = Correcto
repeat-missed = Repetir errores
training-empty = Importa una partida con notas del tutor o añade momentos clave de una partida analizada.
no-exercises = Sin ejercicios
exercise-limit-reached = Límite de ejercicios alcanzado
player-limit-reached = Límite de jugadores alcanzado
could-not-save-progress = No se pudo guardar el progreso
on-screen = En pantalla
check-move = Comprobar jugada
play-then-check = Haz tu jugada y compruébala.
reply = Respuesta
restore-board = Restablece la posición antes de reanudar la partida.

## Puzzles

puzzles = Ejercicios
puzzle-collections = Colecciones de problemas
my-puzzles = Mis problemas
teacher-import = Cargar la ROM de Novag Chess Teacher
teacher-not-found = El archivo elegido no contiene la ROM de Chess Teacher.
teacher-invalid = No se pueden leer los ejercicios de Chess Teacher.
new-puzzle = Nuevo problema
goal = Objetivo
find-the-move = Encontrar la jugada
win = Ganar
defend = Defender
endgames = Finales
solution = Solución
solution-help = Introduce ambos bandos y termina con tu jugada. Hasta 21 medias jugadas.
invalid-solution = Solución no válida
already-in-collection = Ya está en la colección
delete-puzzle = ¿Eliminar el problema?
start-session = Iniciar sesión de práctica
resume-session = Reanudar sesión
replace-session = ¿Sustituir la sesión guardada?
discard = Descartar
discard-session = ¿Descartar la sesión?
session-length = Número de problemas
scheduled-start = Inicio previsto
schedule = Programar
choose-future-time = Elige una hora futura

## Results

rated-games = Partidas puntuadas
rating = Puntuación
provisional = Provisional
failed = Fallidos
streak = Racha
unknown-date = Fecha desconocida
assistance = Ayudas
assisted = Con ayuda
unassisted = Sin ayuda
unknown = Desconocido
engine = Motor
unfinished = Sin terminar
errors-per-game = Errores señalados por partida
annotated-games = Partidas anotadas

## The vintage collection
loading-programs = Cargando equipos de ajedrez…
processor = Procesador
rom-builtin = Integrado
rom-complete = ROM completas
rom-incomplete = ROM incompletas o dañadas
rom-missing = Faltan ROM

installed = Instalados
verify-item = Verificar
item-unchecked = Sin verificar
item-verified = Verificado
item-repair = Reparación incluida en la actualización propuesta
item-unreadable = No se pudo leer el archivo
favourites = Favoritos
share-cid = ¿Compartir CID y ruta con gateway.pinata.cloud?
rom-link-help = Para verificar el CID o usar WebTorrent usa el instalador HTTPS e importa aquí el ZIP de ROMs.
rom-link-invalid = Introduce un enlace HTTPS o una dirección IPFS
rom-direct = Importar enlace en el dispositivo
rom-direct-confirm = ¿Descargar este archivo HTTPS en la tarjeta SD e instalar todos los conjuntos completos? Se conservan los existentes.
download-failed = No se pudo descargar este archivo

## Settings and updates

sound = Sonido
speech-phone = En este teléfono
speech-enable = Anunciar jugadas
speech-loading = Cargando voz…
speech-card = Usar la voz de la tarjeta SD
speech-index = El índice de voz está incompleto o no es válido. Revisa el paquete de voz de la tarjeta SD.
speech-card-failed = No se puede reproducir la voz de la tarjeta SD. Desmarca la opción para usar una voz local.
speech-volume = Volumen
speech-preview = Escuchar un ejemplo
speech-handover = Anunciar las jugadas solo en este teléfono
speech-local = La voz es local a esta pestaña. Mantén la página visible después de la prueba. El tablero conserva sus sonidos y recupera la voz en cinco segundos si se pierde la conexión.
speech-handover-failed = No se pudieron transferir los anuncios. El tablero conserva su voz.
speech-unavailable = No hay voz local en español. Usa el altavoz del tablero.
speech-failed = Error de reproducción. Vuelve a activar los anuncios o usa el altavoz del tablero.
say-short = enroque corto
say-long = enroque largo
say-takes = captura
say-mate = jaque mate
say-check = jaque
essential = Esencial
diagnostics = Diagnóstico
open-on-device = Abrir en el dispositivo
confirm-restart = Confirma el reinicio en el dispositivo.
update-refused = Comprueba la selección actual y vuelve a intentarlo.

## Backup

backup = Copia de seguridad
backup-contents = Partidas, repertorios, perfiles, etiquetas y cambios de cabeceras.
include-in-zip = Incluir en el ZIP
device-settings-and-progress = Ajustes y progreso
personal-roms = ROM personales
optional-files = Selecciona los archivos opcionales fuera de una partida.
zip-is-private = Guarda en privado el ZIP sin cifrar. Usa una red segura.
download-zip = Descargar ZIP
restore = Restaurar
restored = Restaurados
not-restored = No restaurados
new-files = Archivos nuevos
identical = Idénticos
conflicts = Conflictos
contents = Contenido
restore-keeps = Se conservan los archivos y cambios locales existentes.
invalid-backup = Este ZIP no es una copia de seguridad de FemtoChess
invalid-record = No se pueden leer estos ajustes o resultados
invalid-rom = Estos chips no son los de esta ROM

player-locked = Termina la actividad
temporary-guest = Sin guardar
player-active = Activo
player-loading = Cargando…
local-players = Jugadores locales
rename-player = Cambiar nombre
select-player = Elige un jugador aquí o en el dispositivo.
guest-temporary = Las partidas y los progresos del invitado no se guardan.
player-changed = Ha cambiado el jugador activo. Inténtalo de nuevo.
invalid-player-name = Elige otro nombre de hasta 32 caracteres.
visitor-no-library = El invitado temporal no tiene una biblioteca guardada.
player-failed = No se pudo cargar o guardar el jugador.
