### FemtoChess's texts in Spanish (Spain, neutral).
###
### Register: formal, "usted" (formal imperatives: "Coloque", "Elija"; "su" for "your"). Buttons
### are infinitives or nouns, as Spanish interfaces write them ("Cancelar", "Pista").
### Typography: «…» quotation marks; opening ¿ and ¡; a no-break space U+00A0 between a number
### and % (RAE) and inside "a. m." / "p. m."; decimal comma in units ("3,6 MHz"), version numbers
### keep their point ("Sargon 2.5"). Weekdays and months in lower case, as Spanish writes them.
### Terms: partida, jugada, reloj, libro de aperturas, tablas, jaque mate, ahogado, jaque,
### abandono, enroque (corto, largo), coronación; Rey, Dama, Torre, Alfil, Caballo, Peón; Pista
### (hint), Ajustes (settings), tablero (the e-board), móvil (phone), ordenador or PC (computer),
### aparato (the device), tarjeta (the SD card), rival (opponent), Retro (vintage), nivel,
### profundidad ("prof." where room is short), nodos, coloque (set up the pieces).
### Lichess: Amistosa / Puntuable (casual / rated), Rápida, Clásica, IA de Lichess, Desafío.
### "from your ROM" is always "con su ROM"; a "set" of ROMs is a "juego de ROM", a dump a
### "volcado"; machines are masculine ("el Mephisto", "el Novag Super Expert").
### Cities: the Spanish names Fundéu recommends where Spanish has one (Múnich, Kiev, Tiflis).

## Startup

boot-tables = Leyendo tablas de finales
boot-engine = Iniciando el motor
boot-openings = Cargando aperturas
boot-roms = Comprobando ROM

## Words used on many screens

you = Usted
white = Blancas
black = Negras
random = Al azar
start = Empezar
cancel = Cancelar
panel-open = Panel de máquina
panel-local = Control local
panel-web = Control web
panel-guided = Juego guiado
panel-confirm = ¿Reiniciar la copia?
panel-more = Más teclas
panel-yes = Confirmar
panel-reset = Reiniciar
panel-starting = Iniciando…
panel-failed = Panel no disponible
key-info = Info
key-level = Nivel
key-sound = Sonido
key-go = Inicio
key-back = Atrás
key-forward = Adelante
key-restore = Restaurar
key-colour = Color
key-verify = Verificar
key-easy = Fácil
key-mate = Mate
key-referee = Árbitro
key-sound-info = Info / Sonido
key-display = Pantalla
key-left = −
key-right = +
key-yes = Sí
key-no = No
key-best = Mejor jugada
key-priority = Prioridad
key-duo = Dúo
key-book = Libro
key-moves = Jugadas
key-list = Lista
key-board = Tablero
pair-tab = Dúo
pair-game = Dos jugadores
pair-detail = Jugad ambos colores en el tablero.
cast-off = Emitir
cast-on = En directo
rom-import = Importar ROM
rom-fetch = Descarga en la tarjeta SD
rom-install = Instalando programas
rom-cancelled = Importación cancelada
rom-invalid = Ningún conjunto completo válido
rom-large = Se superó el límite del archivo
rom-failed = Descarga interrumpida
rom-finished = Importación finalizada
rom-existing = ya presentes
rom-hide = Ocultar
close = Cerrar
undo = Deshacer
# Opens the position setup.
set-up = Posición
try-again = Reintentar
new-game = Nueva partida
accept = Aceptar
decline = Rechazar
forget = Olvidar
never = Nunca
# The setting just chosen, as a notice: "Reloj: 15+10".
setting-chosen = { $name }: { $value }
# "Nivel 3": a vintage program's level, Lichess AI's.
level = Nivel { $level }

## Home

home = Inicio
# Home's card that opens New game.
play-card = Jugar
# Under Play: the set-up screen.
or-set-up = o coloque las piezas
analyse = Analizar
online = En línea
puzzles = Ejercicios
openings = Aperturas
openings-detail = Aprender
settings-tile = Ajustes
# Under Settings.
settings-detail = Wi-Fi, voz…
# Analyse, without Gaia's file (its neural network) on the card: short, for a tile of Home.
no-gaia = Falta Gaia

## The recorded games of the card, replayed on the screen and on the board

games-title = Partidas
games-detail = Para repasar
games-played = Jugadas aquí
games-files = Archivos PGN
several-games = Varias partidas
unreadable-game = Ilegible
more-games = Mostrar más
no-games-played = Todavía no hay partidas guardadas en la tarjeta.
no-games-files = Copie archivos PGN en la carpeta «games» de la tarjeta para encontrarlos aquí.
replay = Repasar
replay-cut = El resto de la partida es ilegible.
replay-set-up = Coloque esta posición
replay-set-up-note = El repaso empieza cuando las piezas estén en su sitio.
replay-play = Juegue esta jugada
replay-end = Fin de la partida
take-over = Seguir jugando desde aquí
game-date = { $day } { $month } { $year }

## The puzzles (Lichess's, from the card)

puzzles-missing = Sin instalar
puzzle-theme = Tema
puzzle-any = Un poco de todo
puzzle-any-about = Todos los temas, según salgan
puzzle-mates = Mates
puzzle-tactics = Táctica
puzzle-stages = Fases de la partida
puzzle-level = Nivel
puzzle-easier = Más fácil
puzzle-mine = Mi nivel
puzzle-harder = Más difícil
puzzle-pieces = Piezas en el tablero
puzzle-pieces-any = Sin límite
puzzle-pieces-few = 10 como máximo
puzzle-none = Ninguno en la tarjeta: cambie el tema, el nivel o las piezas.
puzzle-set-up = Coloque el ejercicio
puzzle-another = Otro
puzzle-white-played = Jugada blanca
puzzle-black-played = Jugada negra
puzzle-find = Encuentre la mejor jugada y hágala en el tablero.
puzzle-look = Fíjese en esta pieza.
puzzle-solution = Solución
puzzle-wrong = Esa jugada no
puzzle-wrong-text = Deshágala y siga buscando.
puzzle-right = ¡Bien! La respuesta
puzzle-solved = Resuelto
puzzle-over = Terminado
puzzle-rated = Nivel { $rating }
puzzle-streak = { $count } seguidos
puzzle-next = Siguiente
theme-mate-in-1 = Mate en 1
theme-mate-in-1-about = Basta una jugada
theme-mate-in-2 = Mate en 2
theme-mate-in-2-about = Dos jugadas, pase lo que pase
theme-mate-in-3 = Mate en 3
theme-mate-in-3-about = Tres jugadas, pase lo que pase
theme-mate-in-4 = Mate en 4
theme-mate-in-4-about = Cuatro jugadas por delante
theme-mate-in-5 = Mate en 5 o más
theme-mate-in-5-about = Un largo mate forzado
theme-back-rank-mate = Mate del pasillo
theme-back-rank-mate-about = El rey encerrado en su fila
theme-smothered-mate = Mate de la coz
theme-smothered-mate-about = Un caballo da mate en un rincón
theme-fork = Horquilla
theme-fork-about = Una pieza ataca a dos
theme-pin = Clavada
theme-pin-about = Una pieza que no puede salir
theme-skewer = Ensartada
theme-skewer-about = La mejor pieza está delante
theme-discovered-attack = Ataque a la descubierta
theme-discovered-attack-about = Una pieza se aparta para otra
theme-double-check = Jaque doble
theme-double-check-about = Dos piezas dan jaque
theme-deflection = Desviación
theme-deflection-about = Aleje a un defensor
theme-attraction = Atracción
theme-attraction-about = Atraiga una pieza a otra casilla
theme-sacrifice = Sacrificio
theme-sacrifice-about = Entregue algo para ganar más
theme-hanging-piece = Pieza colgada
theme-hanging-piece-about = Una pieza sin defensa
theme-trapped-piece = Pieza atrapada
theme-trapped-piece-about = Una pieza sin salida
theme-capturing-defender = Capturar al defensor
theme-capturing-defender-about = Elimine lo que protege
theme-clearance = Despeje
theme-clearance-about = Libere una casilla o una línea
theme-intermezzo = Jugada intermedia
theme-intermezzo-about = Antes, una jugada más fuerte
theme-x-ray-attack = Ataque de rayos X
theme-x-ray-attack-about = Ataque a través de una pieza
theme-advanced-pawn = Peón avanzado
theme-advanced-pawn-about = Un peón cerca de coronar
theme-promotion = Coronación
theme-promotion-about = Un peón se convierte en pieza
theme-kingside-attack = Ataque al rey
theme-kingside-attack-about = Contra el rey enrocado
theme-quiet-move = Jugada tranquila
theme-quiet-move-about = Sin jaque ni captura, y decide
theme-defensive-move = Jugada defensiva
theme-defensive-move-about = La jugada que aguanta
theme-zugzwang = Zugzwang
theme-zugzwang-about = Cualquier jugada empeora
theme-opening = Apertura
theme-opening-about = Las primeras jugadas
theme-middlegame = Medio juego
theme-middlegame-about = Con damas y piezas
theme-endgame = Final
theme-endgame-about = Con pocas piezas
theme-pawn-endgame = Final de peones
theme-pawn-endgame-about = Solo reyes y peones
theme-knight-endgame = Final de caballos
theme-knight-endgame-about = Caballos y peones
theme-bishop-endgame = Final de alfiles
theme-bishop-endgame-about = Alfiles y peones
theme-rook-endgame = Final de torres
theme-rook-endgame-about = Torres y peones
theme-queen-endgame = Final de damas
theme-queen-endgame-about = Damas y peones

## The openings: a repertoire trained on the board, line by line

repertoire = Repertorio
repertoire-known =
    { $count ->
        [one] { $known } de { $count } línea
       *[other] { $known } de { $count } líneas
    }
repertoire-new = Nuevo
repertoire-books = Libros
repertoire-no-files = Copie archivos PGN en la carpeta «repertoires» de la tarjeta, o elija un libro de aperturas.
repertoire-no-line = No hay jugadas para este bando.
repertoire-unreadable = No se puede leer: elija otro.
opening-side = Usted juega
opening-moves = Sus jugadas
opening-from-memory = De memoria
opening-show = Mostrar
opening-set-up = Coloque las piezas
opening-next-set-up = Línea siguiente
opening-from-start = La línea empieza en la primera jugada.
opening-back-reply = Vuelta a la jugada { $number }: otra respuesta.
opening-back-move = Vuelta a la jugada { $number }: otra jugada suya.
opening-your-move = Le toca jugar
opening-other = Esta vez no es esta: otra jugada.
opening-wrong = Fuera del repertorio
opening-leave = Dejar la línea
opening-done = Línea terminada
opening-missed =
    { $count ->
        [one] { $count } fallada
       *[other] { $count } falladas
    }
opening-again = Esta línea volverá.
opening-play-on = Seguir
opening-next = Siguiente

## The set-up screen (no game in progress), and a game a power cut interrupted

set-up-title = Coloque las piezas
set-up-hint =
    Posición inicial: juega con blancas.
    Al revés: juega con negras.
board-disconnected = Tablero desconectado
# The set-up screen while the link to the board is lost.
board-lost-set-up =
    Tablero desconectado.
    Conéctelo para jugar.
interrupted-title = Partida interrumpida
interrupted-hint = Coloque esta posición para continuar, o bien:
resume = Reanudar
# $move: the move's number; $side: white or black, the player's side.
interrupted-detail =
    Jugada { $move } · juega con { $side ->
        [white] blancas
       *[black] negras
    }
# The button that opens the position setup.
set-up-a-position-button = Preparar una posición

## New game

# "Nueva partida" (222 px) does not fit the title's room (about 190 px).
new-game-title = Partida
human-like = Humano
strong = Fuerte
vintage = Retro
elo = Elo
# Under Maia's Elo: the player's own rating. "Ud." (usted): "usted 1720" is too wide there.
you-rated = Ud. { $elo }
gaia-about = Motor de Jean-François Romang y David Rabel, a plena fuerza
# A machine whose ROM is not on the card, in place of its description.
rom-missing = Falta la ROM en la tarjeta: añada la suya con el instalador de FemtoChess
# A vintage program's level: "Nivel 3 · 20 s por jugada".
vintage-module = Módulo · { $name }
vintage-no-module = Sin módulo
vintage-level = Nivel { $level } · { $pace }
# How long a vintage program's level thinks, on the original machine.
vintage-pace-seconds-a-move = { $seconds } s por jugada
vintage-pace-minutes-a-move = { $minutes } min por jugada
vintage-pace-minutes-a-game = { $minutes } min por partida
vintage-pace-moves-in-hours =
    { $moves ->
        [one] 1 jugada
       *[other] { $moves } jugadas
    } en { $hours } h
vintage-pace-moves-in-minutes =
    { $moves ->
        [one] 1 jugada
       *[other] { $moves } jugadas
    } en { $minutes } min

## The clock screen

clock = Reloj
per-move = Por jugada
depth = Profundidad
nodes = Nodos
# Under a time a move's tile: "10 s", then "la jugada" ("diez segundos la jugada"; four tiles a
# row: "por jugada" is too wide).
a-move = la jugada
# Under a depth's and a nodes' tiles (four tiles a row: "profundidad" is too wide).
depth-unit = prof.
nodes-unit = nodos
# The modes' tabs, short.
clock-mode-game = Partida
clock-mode-tournament = Torneo
clock-mode-move = Jugada
clock-mode-depth = Prof.
clock-mode-nodes = Nodos
# A clock by depth or nodes, in a line: "Maia 1500 · prof. 12".
cadence-depth = prof. { $depth }
cadence-nodes = nodos { $nodes }

## The player's own time controls

custom = Otro
custom-clock = Su propio ritmo
field-minutes = Minutos
field-increment = Incremento
field-moves = Jugadas
field-then = Luego
unit-minutes = min
unit-seconds = s
custom-exactly = Exacto
custom-on-average = De media
custom-game = { $minutes } min cada uno, más { $increment } s por jugada
custom-sudden = { $minutes } min cada uno para toda la partida
custom-tournament = { $moves } jugadas en { $minutes } min, luego { $then } min
custom-tournament-increment = { $moves } jugadas en { $minutes } min, luego { $then } min, más { $increment } s por jugada
custom-exact = { $seconds } s por jugada, nunca más
custom-average = Unos { $seconds } s por jugada: más si es difícil, menos si es fácil
custom-depth = El rival calcula { $depth } medias jugadas, sin reloj
custom-nodes = El rival examina { $nodes } posiciones por jugada, sin reloj
custom-use = Usar { $clock }

## The vintage machines' picker

recent = Recientes
strength = Fuerza
maker = Fabricante
# The Strength tab: "unos 1900 Elo" (about 1900 Elo).
near = unos
by-year = por año
# The Maker tab's group of the makers of a single program, and of the programs without one.
other-makers = Otros
# At the end of the Maker tab: the brands name groups of machines, no more.
not-affiliated = Los nombres y las marcas pertenecen a sus propietarios; FemtoChess no está vinculado a ellos.
# The Recent tab before any machine was chosen.
no-recent = Aquí aparecen las máquinas que elija; con una estrella, se quedan aquí.
# A program's version the picker offers first (la versión: feminine).
recommended = recomendada
# The picker's title line: the programs it offers.
on-card = { $count } en la tarjeta
# A maker's line: "41 programas · 22 en la tarjeta".
maker-programs =
    { $count ->
        [one] 1 programa
       *[other] { $count } programas
    }
maker-programs-on-card =
    { $count ->
        [0] ninguno en la tarjeta
       *[other] { $count } en la tarjeta
    }
# The heading of a maker's programs without their ROM: "Sin ROM en la tarjeta · 19".
not-on-card = Sin ROM en la tarjeta · { $count }

## The set-up screen: the link to the e-board

link-waiting-on-device = Esperando el tablero en el puerto USB-A…
link-waiting-on-device-or-bluetooth = Esperando el tablero en el puerto USB-A o por Bluetooth…
# $port: a serial port of the PC, "/dev/ttyACM0".
link-waiting-on = Esperando el tablero en { $port }…
# $name: what the board calls itself.
link-connected = Tablero: { $name }
link-lost = Tablero desconectado: { $why }
link-unplugged = Tablero desconectado
link-unanswered = El tablero aún no responde
link-not-supported = Este tablero aún no es compatible

## The game

# Under the player's name, on their turn: "Usted", then "su turno".
to-move = su turno
you-play-white = Juega con blancas
you-play-black = Juega con negras
# The last move's caption: "Su jugada 12".
you-played = Su jugada { $move }
# $who: the opponent's name: "Jugada 12 de Maia 1500".
played = Jugada { $move } de { $who }
thinking = { $who } está pensando…
engine-lost = { $who } no responde…
engine-taking-up = { $who } repasa la partida…
engine-other-game = { $who } no puede seguir
note-taken-back =
    { $count ->
        [one] Una jugada deshecha
       *[other] { $count } jugadas deshechas
    }
note-other-move-accepted = Se mantiene su jugada para el motor
note-board-fixed = Tablero correcto
note-board-back = Tablero conectado
note-game-resumed = Partida reanudada
# The link to the board is lost: in a local game, the clock waits for it.
board-lost = Tablero desconectado: el reloj espera
# The link to the board is lost in an online game: the server's clock runs.
board-lost-online = Tablero desconectado: su reloj corre
# How a game ended, then its outcome: "Jaque mate · ha ganado".
game-end-checkmate = Jaque mate
game-end-stalemate = Ahogado
game-end-insufficient-material = Material insuficiente
game-end-timeout = Tiempo agotado
game-end-resignation = Abandono
# Online, a side left the game: not "abandono", which is a resignation.
game-end-abandoned = Desconexión
game-end-draw = Tablas
game-end-aborted = Partida anulada
outcome-draw = tablas
outcome-you-win = ha ganado
outcome-you-lose = ha perdido
# The opponent's move, for the player to make on the board.
plays = { $who } juega
clocks-paused = Relojes en pausa
undo-my-move = Deshacer mi jugada
# The board does not show the position: the pieces to put back or take away.
fix-the-board = Corrija el tablero
# A verb, then the piece and its square in their own column: "Ponga" "♞e4".
put = Ponga
# A verb, then the square in its own column: "Quite" "e4".
clear = Quite
fix-the-board-hint = O coloque una posición anterior de la partida para deshacer jugadas.

## The engine's move said in words: "Knight f6", "d takes e5", "Castles kingside"

piece-pawn = Peón
piece-knight = Caballo
piece-bishop = Alfil
piece-rook = Torre
piece-queen = Dama
piece-king = Rey
spoken-castles-kingside = Enroque corto
spoken-castles-queenside = Enroque largo
# $file: the pawn's file, "d"; $square: "e5".
spoken-pawn-takes = { $file } toma { $square }
# $piece: the piece's name, as above.
spoken-piece-takes = { $piece } toma { $square }
spoken-piece-moves = { $piece } { $square }
# After the move: "b8, corona torre, jaque".
spoken-promotes =
    , corona { $piece ->
        [queen] dama
        [rook] torre
        [bishop] alfil
       *[knight] caballo
    }
spoken-check = , jaque
spoken-checkmate = , jaque mate

## Position setup

set-up-position = Preparar una posición
# Above White and Black: the side to move.
to-move-label = Turno
castling = Enroque
flip = Girar tablero
setup-hint = Coloque las piezas en el tablero.
position-empty-board = El tablero está vacío
position-missing-king = Falta un rey
position-too-many-kings = Demasiados reyes
position-pawns-on-backrank = Hay un peón en la primera o la última fila
position-opposite-check = El bando que no mueve está en jaque
position-impossible-check = Este jaque es imposible
position-too-much-material = Demasiadas piezas
position-illegal = Esta posición no es legal

## The game's other actions

move-now = Jugar ya
switch-sides = Cambiar de bando
takes-white = { $who } toma las blancas
takes-black = { $who } toma las negras
switch-back = Deshacer el cambio
now-white = Ahora lleva blancas
now-black = Ahora lleva negras
set-up-detail = Según las piezas del tablero
sides-switched-white = El jugador toma las blancas desde aquí.
sides-switched-black = El jugador toma las negras desde aquí.

## A phone app on the board

phone-app = App del móvil
phone-app-connected = Conectada
app-asks = La app pide
phone-hint = Juegue en el tablero: la app sigue la partida.
phone-lights = Las luces del tablero, dibujadas aquí.

## Gaia watching, and the hint

hint = Pista
# "Pista: ♘f3".
hint-move = Pista: { $move }
analysis = Análisis
# Back to a game against the engine, from a mode where Gaia watches.
play = Jugar
mode = Modo
best-move = Mejor jugada de Gaia
white-to-move = Juegan blancas
black-to-move = Juegan negras
# Gaia's search, after its name: "Gaia · prof. 22" (beside a big evaluation: short).
depth-value = prof. { $depth }
thinking-short = pensando…
lichess-cloud = Nube de Lichess
# The opening tree's section: "Jugadores 1400–1599 · 12 345 partidas".
players = Jugadores
games =
    { $count ->
        [one] { $count } partida
        [many] { $count } de partidas
       *[other] { $count } partidas
    }
# A move's share of the games: "59 %", with a no-break space (RAE).
percent = { $percent } %

## Lichess

signed-in = Sesión iniciada
signed-in-as = Sesión iniciada como { $user }
scan = Escanee con su móvil
scan-hint = Después toque Autorizar en Lichess. Use la misma red Wi-Fi que el tablero.
checking = Conectando con Lichess…
not-signed-in = No ha iniciado sesión
sign-in = Iniciar sesión
sign-out = Cerrar sesión
cannot-sign-in = No se pudo iniciar sesión
ready-online = Este tablero puede jugar en Lichess.
# The board's sign-in page, for a computer. One line with an address as long as
# 192.168.100.200:8645/K7QX2M.
or-open = PC: { $address }
lichess-denied = Lichess ha denegado el acceso.
lichess-no-network = El tablero no está conectado a ninguna red.
lichess-unreachable = No se puede conectar con Lichess.
lichess-limited = Demasiadas peticiones a Lichess. Vuelva a intentarlo en { $minutes } min.
lichess-unexpected = Respuesta inesperada de Lichess.
lichess-expired = La sesión ya no es válida.
lichess-no-page = No se pudo abrir la página de inicio de sesión: { $detail }
lichess-not-kept = No se pudo guardar la sesión: { $detail }
# $detail: Lichess's own words, in English.
lichess-refused = Lichess: { $detail }
lichess-ai = IA de Lichess
lichess-ai-level = IA de Lichess, nivel { $level }
# The AI on the game screens, where room is short: "IA nivel 3".
ai-level = IA nivel { $level }
casual = Amistosa
rated = Puntuable
no-engine-help = Sin ayuda de motores mientras juega en línea.
looking = Buscando rival
starting = Empezando la partida
anonymous = Anónimo
offer-draw = Ofrecer tablas
accept-draw = Aceptar tablas
draw-offered = Su rival ofrece tablas
opponent-gone = Su rival ha salido de la partida
resign = Abandonar
confirm-resign = ¿Abandonar?
confirm-resign-hint = Toque otra vez para abandonar
abort = Anular
# The hint above it says what is claimed ("Reclamar victoria" does not fit beside two others).
claim-victory = Reclamar
claim-hint = Su rival se ha ido: reclame la victoria
reconnecting = Conexión perdida, reconectando…
challenge = Desafío
random-colours = Colores al azar
# The player's clock, while they make the opponent's move: "Su reloj: 8:05".
your-clock = Su reloj: { $clock }
# Lichess's names for a clock's speed (una partida: feminine).
speed-ultra-bullet = UltraBullet
speed-bullet = Bullet
speed-blitz = Blitz
speed-rapid = Rápida
speed-classical = Clásica

## Settings

playing-profiles = Perfiles de juego
playing-profile = Perfil
profile-save = Guardar como perfil nuevo
profile-missing = No disponible
profile-failed = Error al guardar en la tarjeta
profile-edit = Editar ajustes
profile-rename = Renombrar
profile-copy = Duplicar
profile-use = Usar este perfil
profile-keep = Guardar
profile-engine = Rival
profile-module = Módulo
profile-auto = Automático
profile-colour = Color
profile-taken = Nombre ya en uso
profile-space = Espacio
profile-erase = Borrar
profile-letters = ABC
profile-digits = 123
profile-shift = Mayús.
settings = Ajustes
maias-time = Reflexión de Maia
human-time = Como un humano, según el reloj
instant = Al instante
vintage-time = Máquinas retro
# The vintage machines (feminine plural); "su turno" is the player's.
vintage-live = Siempre activas, piensan en su turno
vintage-real = Tiempo real, paradas en su turno
vintage-fast = Lo más rápido posible
your-rating = Su puntuación
# The player's rating from Lichess: "Lichess, Rápida 1720".
rating-lichess =
    Lichess, { $pool ->
        [bullet] Bullet
        [blitz] Blitz
        [classical] Clásica
       *[rapid] Rápida
    } { $elo }
rating-maia = Nivel de Maia
rating-from-lichess =
    Su puntuación Lichess: { $pool ->
        [bullet] Bullet
        [blitz] Blitz
        [classical] Clásica
       *[rapid] Rápida
    }
rating-settling =
    { $games ->
        [one] 1 partida
       *[other] { $games } partidas
    } · aún incierta
rating-games = Según sus partidas: { $games }
rating-beside = Según sus partidas: { $elo }
rating-set = Fijada a mano
rating-none = Tras una partida con Maia
rating-start-over = Reiniciar
rating-sure = ¿Borrar?
rating-from = De dónde viene
rating-automatic = Automática
rating-by-hand = A mano
maia-as-set = Fijo
maia-follows = Me sigue
your-level = su nivel
result-won = ganada
result-drawn = tablas
result-lost = perdida
not-counted =
    No cuenta: { $why ->
        [guest] invitado
        [hint] pista
        [takeback] deshecha
        [sides] otro bando
        [now] jugada ya
        [position] posición
       *[short] muy corta
    }
guest = Invitado
guest-plays = Juega un invitado
guest-detail = No cuenta para Ud.
who-played = ¿Quién ha jugado?
who-played-detail = La de un invitado no cuenta
who-me = Yo
who-guest = Un invitado
# A choice kept that the device cannot use now: "Study PC · Sin Wi-Fi en este aparato".
kept-unused = { $choice } · { $why }

## Settings › Language

language = Idioma
language-in-use = En uso
language-name-en = Inglés
language-name-fr = Francés
language-name-de = Alemán
language-name-nl = Neerlandés
language-name-es = Español
language-name-it = Italiano

## Settings › Mode (PicoChess's modes)

# Kibitz, Ponder and Brain keep PicoChess's names: Spanish has no short word for them.
mode-normal = Normal
mode-pgn-replay = Reproducir PGN
mode-analysis = Análisis
mode-kibitz = Kibitz
mode-observe = Observar
mode-ponder = Ponder
mode-training = Entrenamiento
mode-remote = Remoto
mode-brain = Brain
# A mode that does not exist yet.
mode-unavailable = { $mode }: aún no disponible
# A mode that needs Gaia, without Gaia's file (its neural network) on the card.
mode-needs-gaia = { $mode }: necesita Gaia en la tarjeta

## Settings › Tutor, the tutor's screen, its news and its comments in the saved game (PicoChess's
## tutor: the player's mistakes caught as they are played, marked ?? ? ?! !! ! !? as chess books do)

# The settings' row, and its page.
tutor = Tutor
# The tutor's levels, on the row and on the page.
tutor-level-off = No
tutor-level-mistakes = Sus errores
tutor-level-players = Errores y jugadores
# On the page, under each level but the one in use: what it does.
tutor-about-off = Nada dicho, nada escrito
tutor-about-mistakes = ? y ?? detienen la partida
tutor-about-players = Y lo que juegan los de su puntuación
# On the page, under the level in use.
tutor-in-use = En uso
# On the row, after the level, when the tutor lacks an engine.
tutor-row-no-gaia = necesita Gaia
tutor-row-no-room = memoria insuficiente
tutor-row-tree-only = solo aperturas
# The same, once in a game's news.
tutor-notice-no-gaia = Tutor: sin Gaia, ningún veredicto
tutor-notice-no-room = Tutor: memoria insuficiente
tutor-notice-tree-only = Tutor: jugadores solo en la apertura
# The marks' names: on the tutor's screen after the mark ("?? Error grave"); in the game's news.
tutor-blunder = Error grave
tutor-mistake = Error
tutor-dubious = Jugada dudosa
# Why the move is bad, under it on the tutor's screen.
tutor-allows-mate = permite el mate
tutor-misses-mate = deja escapar un mate
tutor-loses-queen = pierde la dama
tutor-loses-rook = pierde una torre
tutor-loses-exchange = pierde la calidad
tutor-loses-piece = pierde una pieza
tutor-loses-pawn = pierde un peón
tutor-loses-advantage = pierde su ventaja
tutor-better-move = había una jugada mejor
# The opponent's answer to fear, or the better move, in figurines.
tutor-threat = Amenaza { $move }
tutor-better = Mejor { $move }
# What players of the player's rating play: "El 6 % de los jugadores de 1500 la juega".
tutor-players-share = El { $percent } de los de { $rating } la juega
# The tutor's screen's buttons: the move taken back, or left as it is.
tutor-take-back = Deshacer
tutor-keep = Mantener
# In the saved game's comments, after the evaluation: "Mejor: Bb5 (+0.4)".
tutor-pgn-better = Mejor: { $move } ({ $eval })

## Settings › Sound and voice

sound-and-voice = Sonido y voz
sounds = Sonidos
sounds-off = No
voice-off = No
voice = Voz
voice-in-use = En uso
no-voices = Ninguna de este idioma en la tarjeta
# Whose moves the voice says: "Anunciar" "Rival" / "Ambos".
moves-said = Anunciar
# The sounds (los sonidos): none, the essential ones, all.
essential = Esenciales
all = Todos
man = Hombre
woman = Mujer
# Whose moves the voice says: the opponent's, or both sides'.
opponents = Rival
both-sides = Ambos
try-voice = Probar
no-voice = sin voz

## Settings › Opening book

opening-book = Libro de aperturas
no-book = Sin libro
not-for-maia = Maia no lo usa
no-books-on-card = Ninguno en la tarjeta

## Settings › Computer engine

computer-engine = Motor en un ordenador
board-only = Solo este tablero
in-use = En uso
in-use-not-found = En uso · no se encuentra ahora
paired = Emparejado
tap-to-pair = Toque para emparejar
tap-to-pair-again = Toque para emparejar de nuevo
pairing = Emparejando…
search-again = Buscar de nuevo
no-computer = Inicie femtochess-bridge en un PC
# The pairing's code, as the computer shows it too: "Código 123 456".
pairing-code = Código { $code }
accept-on = Acepte en { $computer }
tap-to-cancel = Toque para cancelar
not-paired = No emparejado: { $why }
pairing-cancelled = cancelado
pairing-not-in-time = fuera de tiempo
pairing-refused = rechazado en el PC
pairing-busy = el PC está ocupado
pairing-not-found = no está en la red
pairing-no-answer = sin respuesta
pairing-not-a-bridge = respuesta extraña
pairing-old-bridge = actualice femtochess-bridge
pairing-old-board = actualice FemtoChess
pairing-not-kept = no se pudo guardar

## Settings › Wi-Fi

wifi = Wi-Fi
checking-wifi = Buscando su red…
not-set-up = Sin configurar
no-network-in-range = Ninguna red al alcance
setting-up = Configurando…
# After the network's name: "Casa · conectado" (the board).
on-it = conectado
connecting = Conectando…
offline = Sin conexión
wifi-connected = Conectado
none-in-range = Ninguna de sus redes está al alcance.
wifi-why = Configure el Wi-Fi con su móvil para jugar en Lichess sin él.
set-up-a-network = Configurar una red
another-network = Otra red
# Beside the QR code, in a narrow column: the phone joins.
scan-wifi-hint = Se conecta a la red del tablero y se abre una página para elegir la suya.
on-your-phone = En su móvil
choose-on-phone = Elija su red en la página y escriba la contraseña.
try-again-on-phone = Vuelva a intentarlo en su móvil.
wrong-password = contraseña incorrecta
not-in-range = fuera de alcance
no-address = la red no da dirección
# A network that failed: "Casa: contraseña incorrecta".
wifi-failed = { $ssid }: { $why }
connecting-to = Conectando a «{ $ssid }»…
could-not-join = No se pudo conectar a «{ $ssid }»: { $why }.
# The board's own network, under the QR code.
own-network = { $network } · contraseña { $password }
# For a phone whose page did not open by itself.
page-address = ¿No aparece la página? Abra { $address }

## Settings › FemtoChess Web

web-enable = Activar
web-allow = Permitir
web-forget-network = ¿Olvidar esta red wifi? La conexión web puede cerrarse.
web-sign-out = ¿Cerrar la sesión de esta cuenta de Lichess?
web-forget-engine = ¿Desvincular este ordenador?
web-switch-engine = ¿Usar este motor en la próxima partida?
web-disable = Desactivar
web-disable-pin = Desactivar PIN
web-stop = Detener la web
web-pin-required = PIN obligatorio
web-require-pin = Exigir PIN
web-no-pin = PIN desactivado
web-pin-warning = Con la web activa, cualquiera en esta red puede controlar FemtoChess y acceder a tus datos.
web-pin-not-saved = No se ha podido guardar el ajuste del PIN.
web-trusted = Solo en una red local de confianza
web-paired = Vinculado
web-restart = Reinicia para vincular

## Settings › Date and time, the time zones, the time set by hand, the clock at rest

date-and-time = Fecha y hora
time-zone = Zona horaria
time = Hora
format-label = Formato
screen-off = Apagar pantalla
clock-at-rest = Reloj en reposo
in-the-top-bar = En la barra superior
time-and-date = Hora y fecha
bar-off = No
# Where the time (la hora) came from, after it: "14:32 · de la red".
from-network = de la red
set-by-hand = ajustada a mano
not-set = sin ajustar
time-not-set = Hora sin ajustar
sets-itself = Se ajusta sola en cuanto haya Wi-Fi
set-it-by-hand = Ajustarla a mano
move-or-touch = Mueva una pieza o toque para jugar
set-the-time = Ajustar la hora
# Keeps the time set by hand.
set = Guardar
# The time set by hand's fields.
time-field-hour = Hora
time-field-minute = Min
time-field-day = Día
time-field-month = Mes
time-field-year = Año
time-format-auto = 24 horas · según el idioma
time-format-24 = 24 horas
time-format-12 = 12 horas
clock-at-rest-after = Tras { $minutes } min · fuera de partida
# The clock at rest's line: "Tablero listo · Maia 1500 · 15+10".
board-ready = Tablero listo · { $opponent } · { $cadence }
region-europe = Europa
region-americas = América
region-asia = Asia
# Africa, Oceania, the Atlantic and Indian Ocean islands, UTC (las regiones: feminine).
region-other = Otras
# The time on 12 hours: "2:32 p. m." (RAE), a no-break space inside.
time-am = a. m.
time-pm = p. m.
# Dates: "mié, 16 dic", "miércoles, 16 de diciembre", "miércoles, 16 de diciembre de 2026".
date-short = { $weekday }, { $day } { $month }
date-long = { $weekday }, { $day } de { $month }
date-full = { $weekday }, { $day } de { $month } de { $year }
weekday-sunday = domingo
weekday-monday = lunes
weekday-tuesday = martes
weekday-wednesday = miércoles
weekday-thursday = jueves
weekday-friday = viernes
weekday-saturday = sábado
weekday-short-sunday = dom
weekday-short-monday = lun
weekday-short-tuesday = mar
weekday-short-wednesday = mié
weekday-short-thursday = jue
weekday-short-friday = vie
weekday-short-saturday = sáb
month-january = enero
month-february = febrero
month-march = marzo
month-april = abril
month-may = mayo
month-june = junio
month-july = julio
month-august = agosto
month-september = septiembre
month-october = octubre
month-november = noviembre
month-december = diciembre
month-short-january = ene
month-short-february = feb
month-short-march = mar
month-short-april = abr
month-short-may = may
month-short-june = jun
month-short-july = jul
month-short-august = ago
month-short-september = sept
month-short-october = oct
month-short-november = nov
month-short-december = dic

## The voice commands: what the player says, at a touch of the microphone, and their settings

voice-commands = Órdenes de voz
voice-commands-missing = Faltan los archivos en la tarjeta
touch-to-speak = Tocar para hablar
touch-to-speak-about = El micrófono se abre a cada toque
after-femto = Después de «Femto»
always-listening = Siempre a la escucha
later = Más adelante
voice-commands-off = Desactivadas
voice-commands-off-about = El micrófono sigue apagado
what-to-say = Qué se puede decir
say-a-move = Una jugada
say-letters = Las letras, más seguras
say-a-question = Una pregunta
say-an-order = Una orden
touch-and-speak = Tocar y hablar
listening = Le escucho
may-say = «{ $one }», «{ $two }», «{ $three }»…
not-understood = No he entendido
try-radio = Pruebe «{ $phrase }», con las palabras de radio
which-move = ¿{ $first } o { $second }?
neither-move = Ninguna
said-words = «{ $phrase }»
not-what-i-said = No, no es eso
resign-sure = ¿Abandonar la partida?
resign-yes = Sí, abandonar
draw-sure = ¿Tablas?
draw-yes = Sí, tablas
yes-or-no = Diga «{ $yes }» o «{ $no }»
time-left = Le quedan { $clock }
queens = Su dama: { $yours } · la rival: { $theirs }

## Settings › Lend your voice, and the voice recorder's screens

voice-title = Prestar mi voz
voice-summary = Ayude a entender la voz
voice-intro = FemtoChess aprende a entender las jugadas dichas en voz alta. Lea 89 líneas cortas: se tarda unos diez minutos.
voice-restarts = El aparato se reinicia para grabar. Los archivos se quedan en la tarjeta SD: los envía usted.
voice-go-on = Continuar
voice-you = Usted
voice-native = El español es su lengua materna
voice-yes = Sí
voice-no = No
voice-age = Su edad
voice-age-1 = < 13
voice-age-2 = 13-17
voice-age-3 = 18-59
voice-age-4 = 60 o más
voice-gender = Usted es (opcional)
voice-woman = Mujer
voice-man = Hombre
voice-skip = Omitir
voice-next = Siguiente
voice-agreement = Su autorización
voice-agree = Mis grabaciones se usan para entrenar y probar el reconocimiento de voz de FemtoChess. Puedo cambiar de opinión: entonces se borran.
voice-parent = Como padre o madre de quien lee, acepto que estas grabaciones se usen para entrenar y probar el reconocimiento de voz de FemtoChess. Puedo cambiar de opinión.
voice-publish = También pueden publicarse (CC BY 4.0)
voice-accept = Acepto
voice-table = El aparato en la mesa
voice-distance = A entre 30 y 50 cm. No hable: escucha la habitación.
voice-quiet = No hable ni se mueva
voice-hint-1 = Una palabra cada vez.
voice-hint-2 = Jugadas especiales y luego órdenes, como a alguien sentado enfrente.
voice-hint-3 = Jugadas. «Foxtrot 3» se dice «foxtrot tres».
voice-hint-4 = «Femto» servirá para despertar el aparato.
voice-hint-5 = Lea este texto como si se lo contara a un amigo. Toque la pantalla para hacer una pausa.
voice-hint-6 = Veinte segundos de la habitación, sin hablar ni moverse.
voice-redo = Repetir
voice-pause = Pausa
voice-paused = En pausa
voice-paused-text = Puede apagar el aparato y seguir más tarde, desde los ajustes.
voice-play = Jugar
voice-erase = Borrar
voice-erase-sure = ¿Borrar?
voice-carry-on = Seguir
voice-listen = Escuchar
voice-reviewing = Toque una fallida
voice-asked = ¿Todo bien?
voice-stop = Parar
voice-again = Otra vez
voice-all-good = Todo bien
voice-redo-red = Repetir ({ $n })
voice-faint = muy débil
voice-too-loud = muy fuerte
voice-short = muy corta
voice-thanks = ¡Gracias!
voice-on-card = { $size } MB, en la tarjeta SD
voice-send = Salude en el foro. Recibirá un mensaje privado: respóndalo con este archivo, desde un ordenador.
voice-problem = No se pudo escribir en la tarjeta SD.

## Settings › Updates: the firmware's version, a new release, its download and its install

updates = Actualizaciones
updates-not-checked = { $version } · sin comprobar
updates-checking = { $version } · comprobando…
updates-up-to-date = { $version } · al día
updates-available = Nueva: { $release }
updates-downloading = Descargando { $percent }
updates-ready = { $release } lista para instalar
updates-ready-files = Archivos nuevos listos
updates-failed = { $version } · sin actualizar
updates-notice = FemtoChess { $release } disponible: Ajustes › Actualizaciones
updates-updated = Actualizado a FemtoChess { $version }
# Home, at the start: a file of the player's on the card could not be read whole.
files-damaged = Archivo dañado, copia guardada: { $files }

crash-error = Fallo en el último arranque: { $message }
crash-frozen = El aparato no respondía: se ha reiniciado solo.
crash-unknown = El último arranque falló.
crash-report = Informe del fallo en la tarjeta: { $path }
crash-card-left-out = Iniciado sin leer la tarjeta. Reinicie para leerla.

updates-firmware = FemtoChess { $version }
updates-release = FemtoChess { $release } está disponible
updates-text-not-checked = Aún sin comprobar.
updates-text-checking = Buscando una versión nueva…
updates-text-up-to-date = Al día: la versión { $release } es la última.
updates-text-available = Tiene la { $version }. Nada cambia hasta que reinicie.
updates-text-offered = Al día. Novedades de la versión { $release }: marque lo que quiera añadir.
updates-downloading-release = Descargando FemtoChess { $release }
updates-progress = { $done } de { $total }
updates-ready-headline = FemtoChess { $release } está listo
updates-text-ready = Se instala al reiniciar el tablero, en un minuto aproximadamente: mantenga el tablero encendido hasta el final.
updates-ready-files-headline = Los archivos nuevos están en la tarjeta
updates-text-ready-files = Se usarán en cuanto el tablero se reinicie.
updates-installing = Instalando FemtoChess { $release }
updates-text-installing = El tablero se reinicia para instalarlo. Manténgalo encendido hasta el final.
updates-text-writing = No apague el tablero. Se reinicia solo en un minuto aproximadamente.
updates-firmware-row = Firmware { $version }
updates-files =
    { $count ->
        [one] { $count } archivo
       *[other] { $count } archivos
    }
updates-withdrawn = Retirados
updates-removed =
    { $count ->
        [one] Un archivo sale de la tarjeta
       *[other] { $count } archivos salen de la tarjeta
    }
updates-check-now = Comprobar
updates-download = Descargar { $size }
updates-restart-to-install = Reiniciar e instalar
updates-restart-to-use = Reiniciar
updates-after-the-game = Las actualizaciones esperan al final de la partida.
megabytes = { $size } MB
update-failed-offline = No se pudo contactar con el servidor de actualizaciones: ¿tiene el Wi-Fi acceso a Internet?
update-failed-server = El servidor de actualizaciones respondió con un error ({ $status }).
update-failed-signature = Esta versión no está firmada por FemtoChess: rechazada.
update-failed-manifest = No se pudo leer la lista de archivos de esta versión.
update-failed-later = Esta versión necesita un FemtoChess más reciente: instálela con el instalador de FemtoChess.
update-failed-space = No hay espacio suficiente en la tarjeta: hacen falta { $needed } y hay { $free } libres.
update-failed-file = Un archivo no era el correcto ({ $file }): no ha cambiado nada.
update-failed-cut = Se cortó la conexión: no ha cambiado nada.
update-failed-card = No se pudo escribir en la tarjeta.
update-failed-install = No se pudo instalar el firmware nuevo.

## What the board asks on its squares, as notices

# A book chosen on the board.
book-chosen = Libro: { $name }
book-chosen-not-for-maia = Libro: { $name } ({ not-for-maia })
maia-level-chosen = Maia juega a { $elo } Elo
# A level asked of Gaia on the board.
full-strength = Gaia juega a plena fuerza
engine-chosen = Motor: { $name }
mode-chosen = Modo: { $mode }
switching-off = Apagando
restarting = Reiniciando

## Why what needs a part of the device is greyed: it has none, or the part did not start

part-absent-eboard = Sin puerto para tablero
part-absent-card = Sin tarjeta SD
part-absent-ble = Sin Bluetooth en este aparato
part-absent-wifi = Sin Wi-Fi en este aparato
part-absent-audio-out = Sin sonido en este aparato
part-absent-microphone = Sin micrófono en este aparato
part-failed-eboard = El puerto de tablero no arranca
part-failed-card = No se puede leer la tarjeta SD
part-failed-ble = El Bluetooth no arranca
part-failed-wifi = El módulo de radio no arranca
part-failed-audio-out = El chip de sonido no arranca
part-failed-microphone = Los micrófonos no arrancan
# The same, short enough for a tile of Home.
part-absent-short-eboard = Sin tablero
part-absent-short-card = Sin tarjeta SD
part-absent-short-ble = Sin Bluetooth
part-absent-short-wifi = Sin Wi-Fi
part-absent-short-audio-out = Sin sonido
part-absent-short-microphone = Sin micrófono
part-failed-short-eboard = Error del puerto
part-failed-short-card = Error de la SD
part-failed-short-ble = Error de Bluetooth
part-failed-short-wifi = Error de Wi-Fi
part-failed-short-audio-out = Error de sonido
part-failed-short-microphone = Error de micros

## The phone's page on the board's own network, to choose a network (Wi-Fi set-up)

wifi-page-title = Wi-Fi de FemtoChess
wifi-page-choose = Elija la red que usará su tablero y escriba la contraseña.
wifi-page-choose-one = Elija una red o escriba su nombre.
wifi-page-none-seen = El tablero no ve ninguna red: escriba su nombre abajo.
wifi-page-other = Otra red
wifi-page-password = Contraseña
wifi-page-show = Mostrar la contraseña
wifi-page-join = Conectar
wifi-page-keep-open = Mantenga esta página abierta.
wifi-page-done = Puede cerrar esta página: su móvil vuelve a su propia red.
wifi-page-joining = Conectando a «{ $ssid }»…
wifi-page-joined = Su tablero está conectado a «{ $ssid }».
wifi-page-failed = No se pudo conectar a «{ $ssid }»: { $why }.
wifi-page-wrong-password = contraseña incorrecta
# The network (la red) the board does not see.
wifi-page-not-found = el tablero no la ve
wifi-page-no-address = no ha dado ninguna dirección al tablero
# Read aloud by a phone's screen reader, for a network's bars.
wifi-page-signal = señal del { $percent } %

## The phone's page that signs in to Lichess

signin-page-outdated = Este enlace de inicio de sesión ha caducado
signin-page-cancelled = Inicio de sesión cancelado
signin-page-failed = Error al iniciar sesión
signin-page-scan-again = Vuelva a escanear el código del tablero.
signin-page-done = Su tablero ya puede jugar en Lichess. Puede cerrar esta página.
signin-page-signed-in-as = Sesión iniciada como { $user }
signin-page-not-found = No encontrado

## The vintage programs: what each is, under its name (never translated), on New game for a program without levels.
## Names of people, makers, machines and places stay as they are.

vintage-about-microchess = Programa de Peter Jennings para el KIM-1, el primero que se vendió para un ordenador doméstico
vintage-about-sargon25 = Sargon de Dan y Kathe Spracklen en el Auto Response Board de AVE, con su ROM
vintage-about-gms30 = Sargon 3.0 de los Spracklen, módulo Grand Master Series de AVE para el Auto Response Board, con su ROM
vintage-about-gms40 = Sargon 4.0 de los Spracklen, módulo Grand Master Series de AVE para el Auto Response Board, con su ROM
vintage-about-sargon35 = Sargon 3.5 de los Spracklen, un módulo para el Auto Response Board, con su ROM
vintage-about-arbv2 = Sargon 4.0 de los Spracklen en el ARB V2 de Steve Braid (2012), con su ROM
vintage-about-rebel5 = Programa de Ed Schröder para el tablero modular de Mephisto, con su ROM
vintage-about-mm4 = Programa de Ed Schröder para el tablero modular de Mephisto, con su ROM
vintage-about-mm5 = Programa de Ed Schröder para el tablero modular de Mephisto, con su ROM
vintage-about-ssensor4 = Primer programa de David Kittinger para el tablero de presión de Novag, con su ROM
vintage-about-const = Nuevo programa de David Kittinger para el tablero de presión de Novag, con su ROM
vintage-about-const36 = El programa mejorado del Constellation, en un 65C02 a 3,6 MHz, con su ROM
vintage-about-constq = El último Constellation, en un 65C02 a 4 MHz, con su ROM
vintage-about-supercon = Programa táctico de David Kittinger para el tablero de presión de Novag, con su ROM
vintage-about-fexcel12a = Primer programa del Excellence, modelo EP12, con su ROM
vintage-about-fexcel12 = El otro programa del modelo EP12, en un 65C02 a 4 MHz, con su ROM
vintage-about-fexcela = Programa de Dan y Kathe Spracklen para el tablero de presión de Fidelity, con su ROM
vintage-about-fexcel = Programa posterior del Excellence, también el del Voice Excellence, con su ROM
vintage-about-fexcelp = Programa de Dan y Kathe Spracklen para el tablero de presión de Fidelity, con su ROM
vintage-about-granits = El Par Excellence de Peter Reckwitz en un 65C02 a 8 MHz, de Remote Control Systems, con su ROM
vintage-about-glasgow = El Mephisto 68000 de Thomas Nitsche y Elmar Henne, campeón mundial de microordenadores en 1984, con su ROM
vintage-about-amsterd = El Mephisto 68000 de Richard Lang, campeón mundial de microordenadores en 1985, con su ROM
vintage-about-amsterdg = El Amsterdam de Richard Lang en la placa del Glasgow, con su ROM
vintage-about-dallas16 = El Mephisto 68000 de Richard Lang, campeón mundial de microordenadores en 1986, con su ROM
vintage-about-dallas16g = El Dallas de Richard Lang en la placa del Glasgow, con su ROM
vintage-about-roma16 = El Mephisto 68000 de Richard Lang, campeón mundial de microordenadores en 1987, con su ROM
vintage-about-roma16g = El Roma de Richard Lang en la placa del Glasgow, con su ROM
vintage-about-dallas32 = El Dallas de Richard Lang en un 68020 a 14 MHz, un Mephisto de 32 bits, con su ROM
vintage-about-dallas32a = Otra versión del Dallas 68020 de Richard Lang, con su ROM
vintage-about-roma32 = El Roma de Richard Lang en un 68020 a 14 MHz, un Mephisto de 32 bits, con su ROM
vintage-about-const36a = Programa Quattro de David Kittinger para el Novag Constellation de 3,6 MHz, con su ROM
vintage-about-cexpert = Programa de David Kittinger para el Novag Constellation Expert, con su ROM
vintage-about-cfortea = Programa de David Kittinger para el Novag Constellation Forte, versión A, con su ROM
vintage-about-cfortea1 = Programa de David Kittinger para el Novag Constellation Forte, versión A (segundo juego de ROM), con su ROM
vintage-about-cforteb = Programa de David Kittinger para el Novag Constellation Forte, versión B, con su ROM
vintage-about-cforteb1 = Programa de David Kittinger para el Novag Constellation Forte, versión B (segundo juego de ROM), con su ROM
vintage-about-sexperta = Programa de David Kittinger para el Novag Super Expert, versión A, con su ROM
vintage-about-sexperta1 = Programa de David Kittinger para el Novag Super Expert, versión A (segundo juego de ROM), con su ROM
vintage-about-sexperta2 = Programa de David Kittinger para el Novag Super Expert, versión A (tercer juego de ROM), con su ROM
vintage-about-sexpertb = Programa de David Kittinger para el Novag Super Expert, versión B, con su ROM
vintage-about-sexpertc = Programa de David Kittinger para el Novag Super Expert, versión C 3.6, con su ROM
vintage-about-sexpertc1 = Programa de David Kittinger para el Novag Super Expert, versión C 3.0, con su ROM
vintage-about-sexpertc2 = Programa de David Kittinger para el Novag Super Expert, versión C 1.2, con su ROM
vintage-about-sfortea = Programa de David Kittinger para el Novag Super Forte, versión A, con su ROM
vintage-about-sfortea1 = Programa de David Kittinger para el Novag Super Forte, versión A (segundo juego de ROM), con su ROM
vintage-about-sfortea2 = Programa de David Kittinger para el Novag Super Forte, versión A (tercer juego de ROM), con su ROM
vintage-about-sforteb = Programa de David Kittinger para el Novag Super Forte, versión B, con su ROM
vintage-about-sfortec = Programa de David Kittinger para el Novag Super Forte, versión C 3.6, con su ROM
vintage-about-sfortec1 = Programa de David Kittinger para el Novag Super Forte, versión C 1.2, con su ROM
vintage-about-sgalaxyb = Programa de Frans Morsch para el CXG Sphinx Galaxy (versión 1.03), con su ROM
vintage-about-sgalaxya = Programa de Frans Morsch para el CXG Sphinx Galaxy (versión 2.00), con su ROM
vintage-about-sgalaxy = Programa de Frans Morsch para el CXG Sphinx Galaxy, con su ROM
vintage-about-sdtora = Programa de Frans Morsch para el CXG Sphinx Dominator (versión 2.04), con su ROM
vintage-about-sdtor = Programa de Frans Morsch para el CXG Sphinx Dominator, con su ROM
vintage-about-scmder = Programa de Frans Morsch para el CXG Sphinx Commander, con su ROM
vintage-about-y532xl = Programa de Ulf Rathsman para el Yeno 532 XL, con su ROM
vintage-about-mondial = El Nona de Frans Morsch para el Mephisto Mondial, con su ROM
vintage-about-bup = Módulo de blitz y problemas de Ulf Rathsman para los tableros modulares de Mephisto, con su ROM
vintage-about-bupa = Módulo de blitz y problemas de Ulf Rathsman para los tableros modulares de Mephisto, con su ROM
vintage-about-bupb = Módulo de blitz y problemas de Ulf Rathsman para los tableros modulares de Mephisto, con su ROM
vintage-about-bupp = Prototipo del B&P de Ulf Rathsman a 2 MHz, con su ROM
vintage-about-mm2 = Programa de Ulf Rathsman para el Mephisto MM II (v4.00), con su ROM
vintage-about-mm2a = Programa de Ulf Rathsman para el Mephisto MM II (v3.00), con su ROM
vintage-about-mm2b = Programa de Ulf Rathsman para el Mephisto MM II (v2.00), con su ROM
vintage-about-mm2c = Programa de Ulf Rathsman para el Mephisto MM II, un juego de ROM anterior, con su ROM
vintage-about-mm2d = Programa de Ulf Rathsman para el Mephisto MM II, un juego de ROM anterior, con su ROM
vintage-about-mm2e = Programa de Ulf Rathsman para el Mephisto MM II, un juego de ROM anterior, con su ROM
vintage-about-mm2f = Programa de Ulf Rathsman para el Mephisto MM II, un juego de ROM anterior, con su ROM
vintage-about-mm2nona = El Nona de Frans Morsch en la placa del Mephisto MM II, campeón de los Países Bajos en 1985, con su ROM
vintage-about-smondial = Programa de Frans Morsch para el Mephisto Super Mondial, con su ROM
vintage-about-smondialab = Programa de Frans Morsch para el Mephisto Super Mondial (AB), con su ROM
vintage-about-smondialb = Programa de Frans Morsch para el Mephisto Super Mondial (B), con su ROM
vintage-about-rebel5a = Programa de Ed Schröder para el Mephisto Rebell 5,0, otro juego de ROM, con su ROM
vintage-about-rebel5b = Programa de Ed Schröder para el Mephisto Rebell 5,0, otro juego de ROM, con su ROM
vintage-about-mm4a = Programa de Ed Schröder para el Mephisto MM IV (v7.00), con su ROM
vintage-about-mm4b = Programa de Ed Schröder para el Mephisto MM IV (v6.00), con su ROM
vintage-about-mm4tk = El programa MM IV de Ed Schröder, modificado para el TurboKit de 18 MHz, con su ROM
vintage-about-montec = Programa de Frans Morsch para el Mephisto Monte Carlo, con su ROM
vintage-about-monteca = Programa de Frans Morsch para el Mephisto Monte Carlo (MC2), con su ROM
vintage-about-mondial2 = Programa de Frans Morsch para el Mephisto Mondial II, con su ROM
vintage-about-mega4 = Programa de Ed Schröder para el Mephisto Mega IV, con su ROM
vintage-about-mega4a = Programa de Ed Schröder para el Mephisto Mega IV, otro juego de ROM, con su ROM
vintage-about-smondial2 = Programa de Ed Schröder para el Mephisto Super Mondial II, con su ROM
vintage-about-academy = Programa de Ed Schröder para el Mephisto Academy, con su ROM
vintage-about-academyg = Programa de Ed Schröder para el Mephisto Academy, en alemán, con su ROM
vintage-about-academyga = Programa de Ed Schröder para el Mephisto Academy, en alemán, con su ROM
vintage-about-academygb = Programa de Ed Schröder para el Mephisto Academy, en alemán, con su ROM
vintage-about-academyd = Programa de Ed Schröder para el Mephisto Academy, en neerlandés, con su ROM
vintage-about-academytt = El programa Polgar de Ed Schröder en el Mephisto Academy (prototipo), con su ROM
vintage-about-mm4rebel = El programa Polgar de Ed Schröder en un módulo Mephisto MM IV, campeón mundial en 1989, con su ROM
vintage-about-montec4 = Programa de Ed Schröder para el Mephisto Monte Carlo IV, con su ROM
vintage-about-polgara = Programa de Ed Schröder para el Mephisto Polgar (v1.10), con su ROM
vintage-about-polgar = Programa de Ed Schröder para el Mephisto Polgar, con su ROM
vintage-about-polgar10 = Programa de Ed Schröder para el Mephisto Polgar de 10 MHz, con su ROM
vintage-about-polgar101 = Programa de Ed Schröder para el Mephisto Polgar de 10 MHz (v10.1), con su ROM
vintage-about-montec4le = Programa de Ed Schröder para el Mephisto Monte Carlo IV Limited Edition, con su ROM
vintage-about-mm5a = Programa de Ed Schröder para el Mephisto MM V (v5.0), con su ROM
vintage-about-milano = Programa de Ed Schröder para el Mephisto Milano, con su ROM
vintage-about-milano10 = Programa de Ed Schröder para el Mephisto Milano (v1.02, 10 MHz), con su ROM
vintage-about-milanoa = Programa de Ed Schröder para el Mephisto Milano (v1.01), con su ROM
vintage-about-milanoa10 = Programa de Ed Schröder para el Mephisto Milano (v1.01, 10 MHz), con su ROM
vintage-about-modena = Programa de Frans Morsch para el Mephisto Modena, con su ROM
vintage-about-modenaa = Programa de Frans Morsch para el Mephisto Modena, otro juego de ROM, con su ROM
vintage-about-modenab = Programa de Frans Morsch para el Mephisto Modena, otro juego de ROM, con su ROM
vintage-about-nshort = Programa de Ed Schröder para el Mephisto Nigel Short (Milano 2.00), con su ROM
vintage-about-nshort20 = Programa de Ed Schröder para el Mephisto Nigel Short (Milano 2.00, 20 MHz), con su ROM
vintage-about-nshort10 = Programa de Ed Schröder para el Mephisto Nigel Short (Milano 2.00, 10 MHz), con su ROM
vintage-about-bup25 = Actualización de 2025, por Lars Hjorth, del módulo B&P de Ulf Rathsman para los tableros modulares de Mephisto, con su ROM
vintage-about-mondl68k = El programa Dallas de Richard Lang para el Mephisto Mondial 68000XL, con su ROM
vintage-about-alm16 = Programa de Richard Lang para el módulo Mephisto Almeria 16 Bit (v0.13), con su ROM
vintage-about-alm16a = Programa de Richard Lang para el módulo Mephisto Almeria 16 Bit (v0.121), con su ROM
vintage-about-alm32 = Programa de Richard Lang para el módulo Mephisto Almeria 32 Bit (v0.12), con su ROM
vintage-about-alm32_oc = Programa de Richard Lang para el módulo Mephisto Almeria 32 Bit (24 MHz, CB-Emu), con su ROM
vintage-about-alm32_oc_alt = Programa de Richard Lang para el módulo Mephisto Almeria 32 Bit (24 MHz, MessChess), con su ROM
vintage-about-roma2 = El programa Roma de Richard Lang para el módulo Mephisto Roma II, con su ROM
vintage-about-port16 = Programa de Richard Lang para el módulo Mephisto Portorose 16 Bit, con su ROM
vintage-about-port32 = Programa de Richard Lang para el módulo Mephisto Portorose 32 Bit (v1.04), con su ROM
vintage-about-port32_oc = Programa de Richard Lang para el módulo Mephisto Portorose 32 Bit (v1.04, 24 MHz), con su ROM
vintage-about-port32a = Programa de Richard Lang para el módulo Mephisto Portorose 32 Bit (v1.03), con su ROM
vintage-about-port32a_oc = Programa de Richard Lang para el módulo Mephisto Portorose 32 Bit (v1.03, 24 MHz), con su ROM
vintage-about-port32b = Programa de Richard Lang para el módulo Mephisto Portorose 32 Bit (v1.01), con su ROM
vintage-about-port32b_oc = Programa de Richard Lang para el módulo Mephisto Portorose 32 Bit (v1.01, 24 MHz), con su ROM
vintage-about-port32t = El programa Portorose de Richard Lang en la máquina de torneo Mephisto 68030 (versión doméstica, 36 MHz), con su ROM
vintage-about-lyon16 = Programa de Richard Lang para el módulo Mephisto Lyon 16 Bit (v2.09), con su ROM
vintage-about-lyon16a = Programa de Richard Lang para el módulo Mephisto Lyon 16 Bit (v2.07), con su ROM
vintage-about-lyon32 = Programa de Richard Lang para el módulo Mephisto Lyon 32 Bit, con su ROM
vintage-about-lyon32_oc = Programa de Richard Lang para el módulo Mephisto Lyon 32 Bit (24 MHz), con su ROM
vintage-about-lyon32t = El programa Lyon de Richard Lang en la máquina de torneo Mephisto 68030 (versión doméstica), con su ROM
vintage-about-lyon32t8 = El programa Lyon de Richard Lang en la máquina de torneo Mephisto (50 MHz, 8 MB), con su ROM
vintage-about-van16 = Programa de Richard Lang para el módulo Mephisto Vancouver 16 Bit, con su ROM
vintage-about-van32 = Programa de Richard Lang para el módulo Mephisto Vancouver 32 Bit, con su ROM
vintage-about-van32_oc = Programa de Richard Lang para el módulo Mephisto Vancouver 32 Bit (24 MHz), con su ROM
vintage-about-van32t = El programa Vancouver de Richard Lang en la máquina de torneo Mephisto 68030 (versión doméstica), con su ROM
vintage-about-van32t8 = El programa Vancouver de Richard Lang en la máquina de torneo Mephisto (50 MHz, 8 MB), con su ROM
vintage-about-berl32t8p = El programa TM Berlin de Richard Lang, nunca comercializado, para la máquina de torneo Mephisto, con su ROM
vintage-about-berl16 = Programa de Richard Lang para el Mephisto Berlin 68000 (v0.03), con su ROM
vintage-about-berl16_oc = Programa de Richard Lang para el Mephisto Berlin 68000 (v0.03, 24 MHz), con su ROM
vintage-about-berl16a = Programa de Richard Lang para el Mephisto Berlin 68000 (v0.02), con su ROM
vintage-about-berl16a_oc = Programa de Richard Lang para el Mephisto Berlin 68000 (v0.02, 24 MHz), con su ROM
vintage-about-gen32 = Programa de Richard Lang para el módulo Mephisto Genius 68030 (v4.01), con su ROM
vintage-about-gen32_oc = Programa de Richard Lang para el módulo Mephisto Genius 68030 (v4.01, 66 MHz), con su ROM
vintage-about-gen32a = Programa de Richard Lang para el módulo Mephisto Genius 68030 (v4.00), con su ROM
vintage-about-gen32a_oc = Programa de Richard Lang para el módulo Mephisto Genius 68030 (v4.00, 66 MHz), con su ROM
vintage-about-montreal = El programa Roma de Richard Lang para el Mephisto Montreal 68000, con su ROM
vintage-about-berlinp = El programa de Richard Lang, el del Genius, para el Mephisto Berlin Professional 68020, con su ROM
vintage-about-lond16 = El programa London de Richard Lang, la actualización para los módulos Mephisto 16 Bit, con su ROM
vintage-about-lond32 = El programa London de Richard Lang, la actualización para los módulos Mephisto 32 Bit, con su ROM
vintage-about-lond32_oc = El programa London de Richard Lang, la actualización para los módulos Mephisto 32 Bit (24 MHz), con su ROM
vintage-about-lond32t = El programa London de Richard Lang en la máquina de torneo Mephisto 68030 (versión doméstica), con su ROM
vintage-about-lond32t8 = El programa London de Richard Lang en la máquina de torneo Mephisto (50 MHz, 8 MB), con su ROM
vintage-about-gen32l = El programa London de Richard Lang, la actualización para el módulo Mephisto Genius 68030, con su ROM
vintage-about-gen32l_oc = El programa London de Richard Lang, la actualización para el módulo Mephisto Genius 68030 (66 MHz), con su ROM
vintage-about-berl16l = El programa London de Richard Lang, la actualización para el Mephisto Berlin 68000, con su ROM
vintage-about-berl16l_oc = El programa London de Richard Lang, la actualización para el Mephisto Berlin 68000 (24 MHz), con su ROM
vintage-about-berlinpl = El programa London de Richard Lang, la actualización para el Mephisto Berlin Professional, con su ROM
vintage-about-fex68k = Programa de Dan y Kathe Spracklen para el Fidelity Excel 68000, con su ROM
vintage-about-fex68ka = Otro volcado del programa de los Spracklen para el Fidelity Excel 68000, con su ROM
vintage-about-fex68kb = Un tercer volcado del programa de los Spracklen para el Fidelity Excel 68000, con su ROM
vintage-about-fdes2000d = Programa de Dan y Kathe Spracklen para el Fidelity Designer 2000 Display, con su ROM
vintage-about-fdes2100d = Programa de Dan y Kathe Spracklen para el Fidelity Designer 2100 Display, libro de aperturas incluido, con su ROM
vintage-about-fdes2100da = Programa de Dan y Kathe Spracklen para el Fidelity Designer 2100 Display (otra ROM de libro), con su ROM
vintage-about-fex68km2 = Programa de Dan y Kathe Spracklen para el Fidelity Excel 68000 Mach II, con su ROM
vintage-about-fex68km2a = Programa de Dan y Kathe Spracklen para el Fidelity Excel 68000 Mach II, otro volcado, con su ROM
vintage-about-fex68km3 = Programa de Dan y Kathe Spracklen para el Fidelity Excel 68000 Mach III Master 2265, con su ROM
vintage-about-fex68km3a = Programa de Dan y Kathe Spracklen para el Fidelity Excel 68000 Mach III Master 2265, otro volcado, con su ROM
vintage-about-fex68km3b = Programa de Dan y Kathe Spracklen para el Fidelity Excel 68000 Mach III Master 2265, un tercer volcado, con su ROM
vintage-about-feagv2 = Programa de Dan y Kathe Spracklen para el Fidelity Elite Avant Garde V2 (128 KiB), con su ROM
vintage-about-feagv6 = Programa de Dan y Kathe Spracklen para el Fidelity Elite Avant Garde V6 (20 MHz, 512 KiB), con su ROM
vintage-about-feagv6_oc = Programa de Dan y Kathe Spracklen para el Fidelity Elite Avant Garde V6 (25 MHz, 512 KiB), con su ROM
vintage-about-feagv7a_oc = Programa de Dan y Kathe Spracklen para el Fidelity Elite Avant Garde V7 (2) (28 MHz, 1024 KiB), con su ROM
vintage-about-feagv7c_oc = Programa de Dan y Kathe Spracklen para el Fidelity Elite Avant Garde V7 (4) (28 MHz, 1024 KiB), con su ROM
vintage-about-feagv9 = Programa de Dan y Kathe Spracklen para el Fidelity Elite Avant Garde V9 (1) 32 MHz (68030, 1024 KiB), con su ROM
vintage-about-feagv9_oc = Programa de Dan y Kathe Spracklen para el Fidelity Elite Avant Garde V9 (1) 40 MHz (68030, 1024 KiB), con su ROM
vintage-about-feagv9a = Programa de Dan y Kathe Spracklen para el Fidelity Elite Avant Garde V9 (2) 32 MHz (68030, 1024 KiB), con su ROM
vintage-about-feagv9a_oc = Programa de Dan y Kathe Spracklen para el Fidelity Elite Avant Garde V9 (2) 40 MHz (68030, 1024 KiB), con su ROM
vintage-about-feagv9b = Programa de Dan y Kathe Spracklen para el Fidelity Elite Avant Garde V9 (3) 32 MHz (68030, 1024 KiB), con su ROM
vintage-about-feagv9b_oc = Programa de Dan y Kathe Spracklen para el Fidelity Elite Avant Garde V9 (3) 40 MHz (68030, 1024 KiB), con su ROM
vintage-about-feagv9c = Programa de Dan y Kathe Spracklen para el Fidelity Elite Avant Garde V9 (4) 32 MHz (68030, 1024 KiB), con su ROM
vintage-about-feagv9c_oc = Programa de Dan y Kathe Spracklen para el Fidelity Elite Avant Garde V9 (4) 40 MHz (68030, 1024 KiB), con su ROM
vintage-about-feagv3 = Programa de Dan y Kathe Spracklen para el Fidelity Elite Avant Garde V3 (512 KiB), con su ROM
vintage-about-feagv4 = Programa de Dan y Kathe Spracklen para el Fidelity Elite Avant Garde 2265, con su ROM
vintage-about-feagv4a = Programa de Dan y Kathe Spracklen para el Fidelity Elite Avant Garde 2265, otro volcado, con su ROM
vintage-about-feagv4b = Programa de Dan y Kathe Spracklen para el Fidelity Elite Avant Garde 2265, un tercer volcado, con su ROM
vintage-about-feagv5 = El programa de los Spracklen en los dos 68000 del Fidelity Elite Avant Garde V5, con su ROM
vintage-about-feagv7 = Programa de Dan y Kathe Spracklen para el Fidelity Elite Avant Garde 2325 en un 68020, con su ROM
vintage-about-feagv7a = Programa de Dan y Kathe Spracklen para el Fidelity Elite Avant Garde 2325, otro volcado, con su ROM
vintage-about-feagv7b = Programa de Dan y Kathe Spracklen para el Fidelity Elite Avant Garde 2325, un tercer volcado, con su ROM
vintage-about-feagv7c = Programa de Dan y Kathe Spracklen para el Fidelity Elite Avant Garde 2325, un cuarto volcado, con su ROM
vintage-about-fdes2265 = Programa de Dan y Kathe Spracklen para el Fidelity Designer Mach III Master 2265, con su ROM
vintage-about-fdes2265a = Programa de Dan y Kathe Spracklen para el Fidelity Designer Mach III Master 2265, otro volcado, con su ROM
vintage-about-fex68km4 = Programa de Dan y Kathe Spracklen para el Fidelity Excel 68020 Mach IV Master 2325, con su ROM
vintage-about-fex68km4a = Programa de Dan y Kathe Spracklen para el Fidelity Excel 68020 Mach IV Master 2325, otro volcado, con su ROM
vintage-about-feagv10 = El programa de los Spracklen para el Fidelity Elite Avant Garde V10 en un 68040, con su ROM
vintage-about-fdes2325 = Programa de Dan y Kathe Spracklen para el Fidelity Designer Mach IV 68020 Master 2325, con su ROM
vintage-about-premiere = El programa Vancouver de Richard Lang para el Fidelity Elite Premiere, con su ROM
vintage-about-feagv11 = El Fidelity Elite Avant Garde de Wilfried Bucke, con un 68060 y el programa V10 de los Spracklen, con su ROM
vintage-about-diablo68 = Programa de David Kittinger para el Novag Diablo 68000, con su ROM
vintage-about-diablo68a = Programa de David Kittinger para el Novag Diablo 68000, otro volcado, con su ROM
vintage-about-diablo68b = Programa de David Kittinger para el Novag Diablo 68000, un tercer volcado, con su ROM
vintage-about-diablo68c = Programa de David Kittinger para el Novag Diablo 68000, un cuarto volcado, con su ROM
vintage-about-scorpio68 = Programa de David Kittinger para el Novag Scorpio 68000, con su ROM
vintage-about-sphinx40 = El Cyrus 68K de Mark Taylor, asesorado por David Levy, para el CXG Sphinx 40, con su ROM
vintage-about-chmate = El MicroChess de Peter Jennings, mejorado, para el Commodore Chessmate, con su ROM
vintage-about-prodigy = Morphy, basado en Sargon 2.5, para el Applied Concepts Destiny Prodigy, con su ROM
vintage-about-ssystem3 = Programa de Mike Johnson (Philidor Software) para el SciSys Chess Champion Super System III, con su ROM
vintage-about-ssystem4 = Programa de Mike Johnson (Philidor Software) para el SciSys Chess Champion Super System IV, con su ROM
vintage-about-intchess = Programa de Intelligent Games para su propio Intelligent Chess, fabricado por SciSys, con su ROM
vintage-about-cncchess2 = El programa del Computer Chess de Conic (modelo 7012), con su ROM
vintage-about-cncchess2x = El programa del Computer Chess de Conic (modelo 7012, versión modificada), con su ROM
vintage-about-cncchess3 = El programa del Computer Chess de Conic (modelo 7013 Korchnoi), con su ROM
vintage-about-schess = Programa de Julio Kaplan y Craig Barnes para el SciSys Sensor Chess, con su ROM
vintage-about-ccmk5 = Programa de David Broughton y Mark Taylor (Philidor Software) para el SciSys Chess Champion Mark V, con su ROM
vintage-about-prschess = Programa de Julio Kaplan y Craig Barnes para el SciSys President Chess, con su ROM
vintage-about-compan = Programa de Julio Kaplan y Craig Barnes para el SciSys Chess Companion, con su ROM
vintage-about-ccmk6 = Programa de David Broughton y Mark Taylor (Philidor Software) para el SciSys Chess Champion Mark VI, con su ROM
vintage-about-conc = Programa de Ulf Rathsman para el módulo estándar del Conchess, con su ROM
vintage-about-conca = Programa de Ulf Rathsman para el módulo estándar del Conchess, otro volcado, con su ROM
vintage-about-sstar28k = Programa de Julio Kaplan y Craig Barnes para el SciSys Superstar 28K, con su ROM
vintage-about-concgla = El Glasgow de Ulf Rathsman para el Conchess Princhess, con su ROM
vintage-about-concglap = El Glasgow Plus de Ulf Rathsman para el Conchess Plymate, con su ROM
vintage-about-concglapa = El Glasgow Plus de Ulf Rathsman para el Conchess Plymate, otro volcado, con su ROM
vintage-about-tstar432 = Programa de Julio Kaplan y Craig Barnes para el SciSys Kasparov Turbostar 432, con su ROM
vintage-about-tstar432a = Programa de Julio Kaplan y Craig Barnes para el SciSys Kasparov Turbostar 432, volcado de un Superstar 36K, con su ROM
vintage-about-tstar432b = Programa de Julio Kaplan y Craig Barnes para el SciSys Kasparov Turbostar 432, otro volcado, con su ROM
vintage-about-concams = El Amsterdam de Ulf Rathsman para el Conchess Plymate, con su ROM
vintage-about-concams5 = El Amsterdam de Ulf Rathsman para el Conchess Plymate, módulo de 5,5 MHz, con su ROM
vintage-about-concams8 = El Amsterdam de Ulf Rathsman para el Conchess Plymate A2/8, módulo de 8 MHz, con su ROM
vintage-about-stratos = Programa de Julio Kaplan y Craig Barnes para el Saitek Kasparov Stratos, con su ROM
vintage-about-stratosa = Programa de Julio Kaplan y Craig Barnes para el Saitek Kasparov Stratos, otra revisión, con su ROM
vintage-about-tkinga = Programa de Julio Kaplan y Craig Barnes para el Saitek Kasparov Turbo King (versión B), con su ROM
vintage-about-tkingb = Programa de Julio Kaplan y Craig Barnes para el Saitek Kasparov Turbo King (versión B, otra revisión), con su ROM
vintage-about-cc2150 = Programa de Julio Kaplan y Craig Barnes para el Chess Champion 2150, fabricado por Saitek, con su ROM
vintage-about-coronaa = Programa de Julio Kaplan y Craig Barnes para el Saitek Kasparov Corona (versión C), con su ROM
vintage-about-coronab = Programa de Julio Kaplan y Craig Barnes para el Saitek Kasparov Corona (versión C, otra revisión), con su ROM
vintage-about-simultanoa = Programa de Julio Kaplan y Craig Barnes para el Saitek Kasparov Simultano (versión B), con su ROM
vintage-about-simultano = Programa de Julio Kaplan y Craig Barnes para el Saitek Kasparov Simultano (versión C), con su ROM
vintage-about-tking = Programa de Julio Kaplan y Craig Barnes para el Saitek Kasparov Turbo King (versión D), con su ROM
vintage-about-tkingx = Programa de Julio Kaplan y Craig Barnes para el Saitek Kasparov Turbo King II (versión D++ modificada), con su ROM
vintage-about-corona = Programa de Julio Kaplan y Craig Barnes para el Saitek Kasparov Corona (versión D+), con su ROM
vintage-about-coronax = Programa de Julio Kaplan y Craig Barnes para el Saitek Kasparov Corona II (versión D++ modificada), con su ROM
vintage-about-concvicp = El Victoria de Ulf Rathsman para el Conchess Plymate (prototipo), con su ROM
vintage-about-csc = Programa de Dan y Kathe Spracklen para el Fidelity Champion Sensory Chess Challenger, con su ROM
vintage-about-csce = El programa de los Spracklen para el Fidelity Elite Champion Challenger, con su ROM
vintage-about-cscet = El Fidelity Elite Champion que ganó el campeonato del mundo de 1981 en Travemünde, con su ROM
vintage-about-fpres = Programa de Dan y Kathe Spracklen para el Fidelity Prestige Challenger, con su ROM
vintage-about-fpresa = Otro juego de ROM del programa original del Fidelity Prestige Challenger, de Dan y Kathe Spracklen, con su ROM
vintage-about-fpresb = Otro juego de ROM del programa original del Fidelity Prestige Challenger, de Dan y Kathe Spracklen, con su ROM
vintage-about-fpresc = Otro juego de ROM del programa original del Fidelity Prestige Challenger, de Dan y Kathe Spracklen, con su ROM
vintage-about-fpresd = Otro juego de ROM del programa original del Fidelity Prestige Challenger, de Dan y Kathe Spracklen, con su ROM
vintage-about-fprese = Otro juego de ROM del programa original del Fidelity Prestige Challenger, de Dan y Kathe Spracklen, con su ROM
vintage-about-fscc9b = Programa de Dan y Kathe Spracklen para el Fidelity Sensory Chess Challenger «9», revisión B, con su ROM
vintage-about-fscc9c = Programa de Dan y Kathe Spracklen para el Fidelity Sensory Chess Challenger «9», revisión C, con su ROM
vintage-about-fscc9 = Programa de Dan y Kathe Spracklen para el Fidelity Sensory Chess Challenger «9» (rev. D), con su ROM
vintage-about-super9cc = El programa del Elite A/S en el Fidelity Super «9» Sensory Chess Challenger, con su ROM
vintage-about-feas = Programa de Dan y Kathe Spracklen para el Fidelity Elite A/S Challenger, con su ROM
vintage-about-fpresbu = El programa Budapest de los Spracklen para el Fidelity Prestige Challenger, con su ROM
vintage-about-feasbu = El programa Budapest de los Spracklen para el Fidelity Elite A/S Challenger, con su ROM
vintage-about-feasbua = El programa Budapest en el Fidelity Elite A/S modelo EWC (3,58 MHz), con su ROM
vintage-about-fscc9ps = El Sensory 9 de Fidelity Deutschland en un tablero magnético, con su ROM
vintage-about-fpresgla = El programa Glasgow de los Spracklen para el Fidelity Prestige Challenger, con su ROM
vintage-about-feasgla = El programa Glasgow de los Spracklen para el Fidelity Elite A/S Challenger, con su ROM
vintage-about-feasglaa = El programa Glasgow de los Spracklen para el Fidelity Elite A/S Challenger, otro juego de ROM, con su ROM
vintage-about-feasglab = El programa Glasgow de los Spracklen para el Fidelity Elite A/S Challenger, un tercer juego de ROM, con su ROM
vintage-about-fscc12a = El programa de los Spracklen para el Fidelity Sensory Chess Challenger «12», con su ROM
vintage-about-felega = El programa de los Spracklen para el Fidelity Elegance Chess Challenger (modelo AS12), con su ROM
vintage-about-felega1 = El programa de los Spracklen para el Fidelity Elegance Chess Challenger (modelo AS12), otro juego de ROM, con su ROM
vintage-about-felega2 = El programa de los Spracklen para el Fidelity Elegance Chess Challenger (modelo AS12), un tercer juego de ROM, con su ROM
vintage-about-felega3 = El programa de los Spracklen para el Fidelity Elegance Chess Challenger (modelo AS12), un cuarto juego de ROM, con su ROM
vintage-about-feasx = Un prototipo a 5 MHz del Fidelity Elite A/S, con su ROM
vintage-about-fexceld = El programa Excellence de 1987 de los Spracklen en el Fidelity Excel Display, con su ROM
vintage-about-fexcelv = El programa Excellence de 1987 de los Spracklen en el Fidelity Voice Excellence, con su ROM
vintage-about-fexcelpa = Otra ROM del Fidelity Par Excellence, con su ROM
vintage-about-feag = El programa de los Spracklen para el Fidelity Elite Avant Garde (modelo 6081), con su ROM
vintage-about-feagpriv = La conversión del Elite Avant Garde por Fidelity Deutschland, con su ROM
vintage-about-feag2100 = El programa de los Spracklen para el Fidelity Elite Avant Garde 2100, con su ROM
vintage-about-feag2100a = El programa de los Spracklen para el Fidelity Elite Avant Garde 2100, otro juego de ROM, con su ROM
vintage-about-feleg = El programa de los Spracklen para el Fidelity Elegance Chess Challenger (modelo 6085), con su ROM
vintage-about-fscc12 = El programa de los Spracklen para el Fidelity Sensory Chess Challenger «12 B» (modelo 6086), con su ROM
vintage-about-chesstera = El Chesster Challenger parlante de Fidelity, con su ROM
vintage-about-chesster = El Chesster Challenger parlante de Fidelity, versión 1.3, con su ROM
vintage-about-grandmas = El Grand Master de Milton Bradley mueve las piezas con un imán bajo el tablero, con su ROM
vintage-about-fphantom = El Phantom de Fidelity mueve las piezas con un imán bajo el tablero, con su ROM
vintage-about-cphantom = El Chesster Phantom de Fidelity mueve las piezas con un imán bajo el tablero, con su ROM
vintage-about-emirage = El Mirage de Excalibur mueve las piezas con un imán bajo el tablero, con su ROM
vintage-about-kishona = El Kishon Chesster alemán (Fidelity), versión 2.2, con su ROM
vintage-about-kishon = El Kishon Chesster alemán (Fidelity), versión 2.3, con su ROM
vintage-about-compan2 = El LogiChess de Kaare Danielsen para el SciSys Chess Companion II, con su ROM
vintage-about-expchess = El LogiChess de Kaare Danielsen para el SciSys Explorer Chess, con su ROM
vintage-about-turbo16k = Programa de Julio Kaplan y Craig Barnes para el SciSys Kasparov Turbo 16K, con su ROM
vintage-about-t1850 = Programa de 16 niveles de Julio Kaplan y Craig Barnes para el 1850 Deluxe Table Chess de Tandy, fabricado por SciSys, con su ROM
vintage-about-leonardob = Programa de Julio Kaplan y Craig Barnes para el SciSys Kasparov Leonardo (versión 1.0), con su ROM
vintage-about-leonardoa = Programa de Julio Kaplan y Craig Barnes para el SciSys Kasparov Leonardo (versión 1.2), con su ROM
vintage-about-leonardo = Programa de Julio Kaplan y Craig Barnes para el SciSys Kasparov Leonardo, con su ROM
vintage-about-turbos24k = Programa de Julio Kaplan y Craig Barnes para el SciSys Kasparov Turbo S-24K, con su ROM
vintage-about-galileo = Programa de Julio Kaplan y Craig Barnes para el Saitek Kasparov Galileo, con su ROM
vintage-about-conquist = Programa de Julio Kaplan y Craig Barnes para el Saitek Kasparov Conquistador, con su ROM
vintage-about-renaissa = Programa de Julio Kaplan y Craig Barnes para el Saitek Kasparov Renaissance, con su ROM
vintage-about-renaissaa = Programa de Julio Kaplan y Craig Barnes para el Saitek Kasparov Renaissance, segunda ROM, con su ROM
vintage-about-renaissab = Programa de Julio Kaplan y Craig Barnes para el Saitek Kasparov Renaissance, tercera ROM, con su ROM
vintage-about-constjr = Programa de David Kittinger para el Novag Constellation Junior, con su ROM
vintage-about-nvip = Programa de David Kittinger para el Novag VIP, una máquina de teclado, con su ROM
vintage-about-nprimo = Programa de David Kittinger para el Novag Primo, con su ROM
vintage-about-accord = Programa de David Kittinger para el Novag Accord, con su ROM
vintage-about-supremo = Programa de David Kittinger para el Novag Supremo, con su ROM
vintage-about-nsvipc = Programa de David Kittinger para el Novag Super VIP (versión 1.01), con su ROM
vintage-about-nsvipb = Programa de David Kittinger para el Novag Super VIP (versión 1.03), con su ROM
vintage-about-nsvipa = Programa de David Kittinger para el Novag Super VIP (versión 3.6), con su ROM
vintage-about-nsvip = Programa de David Kittinger para el Novag Super VIP, con su ROM
vintage-about-mentor16 = Programa de David Kittinger para el Novag Mentor 16, con su ROM
vintage-about-beluga = Programa de David Kittinger para el Novag Beluga, con su ROM
vintage-about-nsnova = Programa de David Kittinger para el Novag Super Nova, con su ROM
vintage-about-nsnovaa = Programa de David Kittinger para el Novag Super Nova, segunda ROM, con su ROM
vintage-about-enterp = El LogiChess de Kaare Danielsen para el CXG Enterprise «S» de Newcrest, con su ROM
vintage-about-senterp = Programa de Kaare Danielsen para el Super Enterprise de CXG (modelo 210), con su ROM
vintage-about-senterpc = Programa de Kaare Danielsen para el Super Enterprise de CXG (modelo 210.C), con su ROM
vintage-about-scprof = Programa de Frans Morsch para el Sphinx Chess Professor de CXG, con su ROM
vintage-about-y301xl = Programa de Intelligent Chess Software para el Yeno 301 XL, con su ROM
vintage-about-y416xl = Programa de Frans Morsch para el Yeno 416 XL, con su ROM
vintage-about-europa = Programa de un solo chip de Frans Morsch para el Mephisto Europa, con su ROM
vintage-about-triomphe = Programa de Intelligent Chess Software para el Chess King Triomphe, con su ROM
vintage-about-cmpchess = Programa de DataCash Systems para el CompuChess, que se juega con las teclas, con su ROM
vintage-about-ccmk1 = El programa del CompuChess en el Chess Champion MK I de Novag, con su ROM
vintage-about-cmpchess2 = Programa de DataCash Systems para el CompuChess Second Edition, con su ROM
vintage-about-borisa = El primer programa de Applied Concepts para Boris, que se juega con las teclas, con su ROM
vintage-about-boris = El programa de Applied Concepts para Boris (rev. 01), que se juega con las teclas, con su ROM
vintage-about-borisdpl = Programa de Applied Concepts para el Boris Diplomat, que se juega con las teclas, con su ROM
vintage-about-cncchess = El CompuChess Second Edition revisado por Conic para su Computer Chess (modelo 7011), con su ROM
vintage-about-chesstrv = Programa de Philidor Software para el Chess Traveler de SciSys (Novag Pocket Chess), con su ROM
vintage-about-ccdelta1 = La adaptación del Boris Master por SciSys para el Chess Champion Delta-1, con su ROM
vintage-about-cp2000 = Programa de Philidor Software para el Chess Partner 2000 de SciSys, con su ROM
vintage-about-mchess = Programa de Teletape Productions, de Julio Kaplan, para el Computer Chess de Mattel, con su ROM
vintage-about-exechess = Programa de Philidor Software para el Executive Chess de SciSys, con su ROM
vintage-about-tchess = El programa Electronic Chess de Tryom, con su ROM
vintage-about-chesstrvi = Programa de Philidor Software para el Chess Intercontinental Traveler de SciSys, con su ROM
vintage-about-nmicro = El programa Micro Chess de Novag, con su ROM
vintage-about-nmicro2 = Programa de Heuristic Software para el Novag Micro II, con su ROM
vintage-about-mephisto = Programa de Thomas Nitsche y Elmar Henne para el primer Mephisto, con su ROM
vintage-about-mephistoa = Programa de Thomas Nitsche y Elmar Henne para el primer Mephisto, segundo juego de ROM, con su ROM
vintage-about-mephisto1x = Programa de Thomas Nitsche y Elmar Henne para el Mephisto 1X, con su ROM
vintage-about-mephisto2 = Programa de Thomas Nitsche y Elmar Henne para el Mephisto II, con su ROM
vintage-about-mephisto2a = Programa de Thomas Nitsche y Elmar Henne para el Mephisto II, juego de ROM 2, con su ROM
vintage-about-mephisto2b = Programa de Thomas Nitsche y Elmar Henne para el Mephisto II, juego de ROM 3, con su ROM
vintage-about-mephistoe2o = Programa de Thomas Nitsche y Elmar Henne para el primer Mephisto ESB II, con su ROM
vintage-about-mephistoe2 = Programa de Thomas Nitsche y Elmar Henne para el Mephisto ESB II (placa ESB 6000), con su ROM
vintage-about-mephistoe2a = Programa de Thomas Nitsche y Elmar Henne para el Mephisto ESB II, juego de ROM 2, con su ROM
vintage-about-mephistoj = Programa de Thomas Nitsche y Elmar Henne para el Mephisto Junior, con su ROM
vintage-about-mephisto3 = Programa de Thomas Nitsche y Elmar Henne para el Mephisto III, en la placa ESB 6000, con su ROM
vintage-about-mephisto3a = Programa de Thomas Nitsche y Elmar Henne para el Mephisto III, juego de ROM 2, con su ROM
vintage-about-mephisto3b = Programa de Thomas Nitsche y Elmar Henne para el Mephisto III, juego de ROM 3, con su ROM
vintage-about-mephisto3c = Programa de Thomas Nitsche y Elmar Henne para el Mephisto III, juego de ROM 4, con su ROM
vintage-about-mephisto3d = Programa de Thomas Nitsche y Elmar Henne para el Mephisto III, juego de ROM 5, con su ROM
vintage-about-mm1 = Programa de Thomas Nitsche y Elmar Henne para el Mephisto MM I modular, con su ROM
vintage-about-mm1a = Programa de Thomas Nitsche y Elmar Henne para el Mephisto MM I modular, versión A, con su ROM
vintage-about-mmirage = Programa de Thomas Nitsche y Elmar Henne para el Mephisto Mirage, con su ROM
vintage-about-miniscc = Programa de Ron Nelson para el Fidelity Mini Sensory Chess Challenger (versión MCS-48), con su ROM
vintage-about-miniscco = Programa de Ron Nelson para el Fidelity Mini Sensory Chess Challenger (versión Z8), con su ROM
vintage-about-cac_z8 = Programa de Ron Nelson para el Fidelity Mini Sensory · Challenger Advanced Chess (versión Z8), con su ROM
vintage-about-cbo_z8 = Programa de Ron Nelson para el Fidelity Mini Sensory · Challenger Book Openings (versión Z8), con su ROM
vintage-about-classica = Programa de Ron Nelson para el Fidelity Classic (modelo CC8), con su ROM
vintage-about-classic = Programa de Ron Nelson para el Fidelity Classic (modelo 6079), también el del Gambit, con su ROM
vintage-about-gambitv = Programa de Ron Nelson para el Fidelity Gambit Voice, con su ROM
vintage-about-feldo = Programa de Ron Nelson para el Fidelity Eldorado Chess Challenger, fabricado por CXG, con su ROM
vintage-about-im01 = El programa del soviético Elektronika IM-01 de Svetlana, con su ROM
vintage-about-im01t = El programa mejorado del Elektronika IM-01T de Svetlana, con su ROM
vintage-about-im05 = El programa del Elektronika IM-05 de Svetlana, con su ROM
vintage-about-debutm = El programa Mirage de Vladimir Rybinkin para el Debut-M de Energopribor, con su ROM
vintage-about-diogenes501 = Programa de DOS de Jörg Burwitz con su libro de aperturas, desde su archivo
vintage-about-rex230 = Programa de DOS de Larry Kaufman y Don Dailey, desde su archivo
vintage-about-zarkov304 = Programa de DOS de John Stanback, desde su archivo
vintage-about-psion213 = Programa de DOS de Richard Lang, desde su archivo
vintage-about-sargon5 = Programa de DOS de Dan y Kathe Spracklen, desde su archivo
vintage-about-battle = Programa de DOS de Interplay, desde su archivo
vintage-about-battle4000 = { vintage-about-battle }
vintage-about-kgambit = Programa de DOS de Heuristic Software, desde su archivo
vintage-about-cm3000 = { vintage-about-cm2100 }
vintage-about-cm2000 = { vintage-about-cm2100 }
vintage-about-cc2175 = { vintage-about-cstal }
vintage-about-gmchess = { vintage-about-cstal }
vintage-about-cp2150 = { vintage-about-cstal }
vintage-about-ccs = { vintage-about-cstal }
vintage-about-sargon4 = { vintage-about-sargon5 }
vintage-about-sargon3 = { vintage-about-sargon5 }
vintage-about-genius2 = { vintage-about-genius3 }
vintage-about-genius4 = { vintage-about-genius5 }
vintage-about-hiarcs2 = { vintage-about-hiarcs3 }
vintage-about-hiarcs4 = { vintage-about-hiarcs3 }
vintage-about-mcp6 = { vintage-about-mcp5 }
vintage-about-mcp7 = { vintage-about-mcp5 }
vintage-about-decade3 = { vintage-about-rebel12 }
vintage-about-century12 = { vintage-about-rebel12 }
vintage-about-mcp4 = { vintage-about-mcp5 }
vintage-about-mcp8 = { vintage-about-mcp5 }
vintage-about-rebel7 = { vintage-about-rebel12 }
vintage-about-rebel8 = { vintage-about-rebel12 }
vintage-about-rebel9 = { vintage-about-rebel12 }
vintage-about-rebel10 = { vintage-about-rebel12 }
vintage-about-rebel12 = Programa de DOS de Ed Schröder, desde su archivo
vintage-about-cstal = Programa de DOS de Chris Whittington, desde su archivo
vintage-about-tascbase = Programa de DOS de Johan de Koning, desde su archivo
vintage-about-gideon = Programa de DOS de Ed Schröder, desde su archivo
vintage-about-mchess171 = Programa de DOS de Marty Hirsch, desde su archivo
vintage-about-cm2100 = Programa de DOS de The Software Toolworks, desde su archivo
vintage-about-mcp5 = Programa de DOS de Marty Hirsch, desde su archivo
vintage-about-tiger10 = Programa de DOS de Christophe Théron, desde su archivo
vintage-about-nimzo35 = Programa de DOS de Chrilly Donninger, desde su archivo
vintage-about-zeus31 = Programa de DOS de Gerardo Castaño, desde su archivo
vintage-about-wchess105 = Programa de DOS de David Kittinger, desde su archivo
vintage-about-comet = Programa de DOS de Ulrich Türke, desde su archivo
vintage-about-kallisto2 = Programa de DOS de Bart Weststrate, desde su archivo
vintage-about-socrates95 = Programa de DOS de Don Dailey & Larry Kaufman, desde su archivo
vintage-about-fritz2 = Programa de DOS de Frans Morsch, desde su archivo
vintage-about-fritz3 = Programa de DOS de Frans Morsch, desde su archivo
vintage-about-kchess12 = Ark Angles distribuyó K-Chess de Rob McDonell como shareware en Australia. Estas ediciones para DOS juegan a un segundo por jugada sin el libro de aperturas opcional.
vintage-about-kchess15 = { vintage-about-kchess12 }
vintage-about-kchess20 = { vintage-about-kchess12 }
vintage-about-kchess22 = { vintage-about-kchess12 }
vintage-about-siberian106 = Eugene Nalimov publicó Siberian Chess como shareware. FemtoChess elige 60 jugadas en cinco minutos y desactiva el juego aleatorio y el cálculo durante tu turno.
vintage-about-siberian201 = { vintage-about-siberian106 }
vintage-about-siberian215 = { vintage-about-siberian106 }
vintage-about-wappler = Thomas Mally escribió Wappler para DOS en Austria. FemtoChess usa la edición alemana y pide una jugada con la tecla Esc tras dos segundos de tiempo emulado.
vintage-about-chess88 = En Chess88 de Don Berg, las flechas mueven el cursor desde el rey. Supr levanta una pieza e Insert la coloca. FemtoChess envía estas teclas en el nivel uno.
vintage-about-mychess = David Kittinger escribió MyChess. Roy Gillogly diseñó la pantalla de esta edición para IBM PC. FemtoChess usa la versión de alta resolución en el nivel uno.
vintage-about-power53 = PowerChess se distribuyó como shareware para DOS. La versión 5.3 usa las teclas de función para cambiar de bando y ajustar el tiempo por jugada. En la versión 6.0, estas opciones están en el menú Play.
vintage-about-power60 = { vintage-about-power53 }
vintage-about-ychess108 = En 1995, Roman Antonczyk invitaba a los jugadores de YChess para DOS a enviarle una postal. El programa permite introducir las coordenadas de las jugadas con el teclado o seleccionar las casillas con el cursor.
vintage-about-ychess109 = { vintage-about-ychess108 }
vintage-about-ychess110 = { vintage-about-ychess108 }
vintage-about-chessfiz14 = Andreas Herrmann escribió ChessFiz en Turbo Pascal. Calcula dos medias jugadas sin libro de aperturas.
vintage-about-chessfiz16 = { vintage-about-chessfiz14 }
vintage-about-now100 = El programa shareware para DOS de Mark Lefler calcula dos medias jugadas sin libro de aperturas.
vintage-about-nova100 = En Nova Chess de Thomas Starke, el ratón sirve para mover las piezas y usar los menús. FemtoChess selecciona dos medias jugadas de profundidad.
vintage-about-nova111 = { vintage-about-nova100 }
vintage-about-nova112 = { vintage-about-nova100 }
vintage-about-edchess202 = EdChess usa su libro de aperturas y tarda una media de cinco segundos por jugada. No calcula durante el turno del rival.
vintage-about-edchess230 = { vintage-about-edchess202 }
vintage-about-edchess3 = { vintage-about-edchess202 }
vintage-about-bluebush = Bluebush juega en el primero de sus ocho niveles, Novice.
vintage-about-cyrus = Cyrus juega en el nivel 1 con sus libros de aperturas.
vintage-about-kstalker = KnightStalker es la edición estadounidense de Fritz 1, de Frans Morsch.
vintage-about-mephadv = Mephisto Advantage utiliza el motor de Ed Schröder y el libro de aperturas MEPH.
vintage-about-patzer = Patzer, de Roland Pfister, juega con su libro de aperturas y sus tablas de finales.
vintage-about-spoc = SPOC juega en el nivel 1. En la interfaz original se usan las flechas para seleccionar ambas casillas.
vintage-about-bftc = Juega contra BFTC Trainer de Richard Lang, el motor incluido con las lecciones.
vintage-about-mirage174 = Mirage 17.40 juega con su propio libro de aperturas en el nivel de tres minutos.
vintage-about-gandalf21 = Gandalf 2.1 para DOS, de Steen Suurballe, incluye una base de datos de partidas.
vintage-about-diep140 = Vincent Diepeveen presentó esta versión de Diep en el campeonato abierto neerlandés de ajedrez por ordenador.
vintage-about-vchess = Virtua Chess de Titus, edición para DOS de 1995. El ordenador puede jugar con blancas o negras.
vintage-about-phil1360 = Philidor, de David Broughton, juega en modo relámpago a un segundo por jugada. No calcula durante el turno del rival.
vintage-about-phil1420 = { vintage-about-phil1360 }
vintage-about-phil1502 = { vintage-about-phil1360 }
vintage-about-wcc87 = World Class Chess de Softcorp Software apareció en 1987. El tablero gira para que las piezas del jugador siempre queden abajo.
vintage-about-quest31 = { vintage-about-fritz3 }
vintage-about-hiarcs71 = Programa de DOS de Mark Uniacke, desde su archivo
vintage-about-hiarcs6 = Programa de DOS de Mark Uniacke, desde su archivo
vintage-about-hiarcs3 = Programa de DOS de Mark Uniacke, desde su archivo
vintage-about-isichess25 = Programa de DOS de Gerd Isenberg, desde su archivo
vintage-about-genius1 = Programa de DOS de Richard Lang, desde su archivo
vintage-about-genius5 = Programa de DOS de Richard Lang, desde su archivo
vintage-about-genius3 = Programa de DOS de Richard Lang, desde su archivo
vintage-about-centaur3 = Programa de DOS de Viktor Vikhrev, desde su archivo
vintage-about-colossus = Programa de DOS de Martin Bryant, desde su archivo
vintage-about-hiarcs1 = Programa de DOS de Mark Uniacke, desde su archivo
vintage-about-nero53 = Programa de DOS de Jari Huikari, desde su archivo
vintage-about-chesskng = El programa de ajedrez de la consola portátil Chess King de I-Star, con su ROM
vintage-about-cc1 = Programa de Ron Nelson para el Fidelity Chess Challenger, el primer ordenador de ajedrez que se vendió, con su ROM
vintage-about-cc1x = Programa de Ron Nelson para el Fidelity Chess Challenger 1 (visualización modificada de las coordenadas), con su ROM
vintage-about-cc3 = Programa de Ron Nelson para el Fidelity Chess Challenger mejorado (3 niveles), con su ROM
vintage-about-cc10a = Primer programa de Ron Nelson para el Fidelity Chess Challenger «10», con su ROM
vintage-about-cc10 = Programa de Ron Nelson para el Fidelity Chess Challenger «10» (modelo CCX, rev. B), con su ROM
vintage-about-cc10c = Programa de Ron Nelson para el Fidelity Chess Challenger UCC10 (10 niveles), con su ROM
vintage-about-cc7a = Programa de Ron Nelson para el Fidelity Chess Challenger «7» (revisión B), con su ROM
vintage-about-vcca = Programa de Ron Nelson para el Fidelity Voice Chess Challenger, primera ROM (sin la voz), con su ROM
vintage-about-vcc = Programa de Ron Nelson para el Fidelity Voice Chess Challenger (sin la voz), con su ROM
vintage-about-cc7 = Programa de Ron Nelson para el Fidelity Chess Challenger «7», con su ROM
vintage-about-avcc = Programa de Ron Nelson para el Fidelity Advanced Voice Chess Challenger (sin la voz), con su ROM
vintage-about-fscc8 = Programa de Ron Nelson para el Fidelity Sensory Chess Challenger «8», el primer tablero sensorial, con su ROM
vintage-about-vsc = Programa de Ron Nelson para el Fidelity Voice Sensory Chess Challenger (sin la voz), con su ROM
vintage-about-sc2a = El programa del Chess Challenger 10 C de Fidelity, adaptado para el Schachcomputer SC 2 de la RDA, primera ROM, con su ROM
vintage-about-sc2 = El programa del Chess Challenger 10 C de Fidelity, adaptado para el Schachcomputer SC 2 de la RDA (rev. E), con su ROM
vintage-about-regence = El Cyrus de Richard Lang para La Régence de France Double R, con su ROM
vintage-about-chessmsta = Programa de Rüdiger Worbs y Dieter Schultze para el Chess-Master de la RDA, en el primer modelo (2,46 MHz), con su ROM
vintage-about-chessmst = Programa de Rüdiger Worbs y Dieter Schultze para el Chess-Master de la RDA, con su ROM
vintage-about-chessmstdm = Programa de Rüdiger Worbs y Dieter Schultze para el Chess-Master Diamond de la RDA, con su ROM
vintage-about-lc80e = SC-80 en la versión de exportación del ordenador educativo LC 80
vintage-about-poly880s = Programa de ajedrez SC 1 para el Poly-Computer 880
vintage-about-slc1a = SC 1 v2, el segundo programa del kit SLC 1
vintage-about-slc1 = El kit Schach- und Lerncomputer SLC 1 de Dieter Scheuschner, con el programa del Sensory Chess Challenger 8, con su ROM
vintage-about-ch2001 = El Cyrus de Richard Lang para el Chess 2001 de Newcrest (CXG), con su ROM
vintage-about-savant = El MyChess de David Kittinger para el Novag Savant, con su ROM
vintage-about-savant2 = El MyChess de David Kittinger para el Novag Savant II, con un libro de aperturas mayor, con su ROM
vintage-about-robotadv = El MyChess de David Kittinger para el Novag Chess Robot Adversary, que mueve las piezas con un brazo robótico, con su ROM
vintage-about-avrmax = El micro-Max de H.G. Muller en el AVR-Max Chess Computer de Elektor, con su ROM
vintage-about-avrmaxg = El micro-Max de H.G. Muller en el AVR-Max-Schachzwerg de Elektor (en alemán), con su ROM
vintage-about-atm18mcc = El micro-Max de H.G. Muller en el ATM18 Mini Chess Computer de Elektor, con su ROM
vintage-about-cc2schach = El micro-Max de H.G. Muller en el CC2-Schachzwerg de Elektor (en alemán), con su ROM
vintage-about-smchess = Programa de Mark Taylor para el SciSys Mini Chess, con su ROM
vintage-about-tschess = Programa de Mark Taylor para el SciSys Travel Sensor Chess, con su ROM
vintage-about-strong = Programa de Julio Kaplan y Craig Barnes para el SciSys Sensor Chess (Strong Play), con su ROM
vintage-about-csss = Programa de Julio Kaplan y Craig Barnes para el SciSys Sensor Chess (Classical Style Super Strong), con su ROM
vintage-about-hmss = Programa de Julio Kaplan y Craig Barnes para el SciSys Sensor Chess (Hyper Modern Super Strong), con su ROM
vintage-about-fscc6 = Programa de Ron Nelson para el Fidelity Sensory Chess Challenger 6, con su ROM
vintage-about-cac = Programa de Ron Nelson para el Fidelity Mini Sensory II (Challenger Advanced Chess), con su ROM
vintage-about-compan3 = Programa de Julio Kaplan y Craig Barnes para el SciSys Kasparov Companion III, con su ROM
vintage-about-tmate = Programa de Julio Kaplan y Craig Barnes para el Saitek Kasparov Team-Mate, con su ROM
vintage-about-scpchess = CXG Sensor Computachess, con su ROM
vintage-about-scpchessa = CXG Sensor Computachess, con su ROM
vintage-about-ch3008 = CXG Chess 3008, con su ROM
vintage-about-master = Chess King Master, con su ROM
vintage-about-excal = Mephisto Excalibur, con su ROM
vintage-about-excaltm = Mephisto Excalibur WCCC, con su ROM
vintage-about-boris25 = Applied Concepts GGM Boris 2.5, con su ROM
vintage-about-morphy = Applied Concepts GGM Morphy, con su ROM
vintage-about-sandy = Applied Concepts GGM Sandy, con su ROM
vintage-about-steinitz = Applied Concepts GGM Steinitz, con su ROM
vintage-about-chess = BREA Intellect-02 (3 niveles), con su ROM
vintage-about-chess2 = BREA Intellect-02 (4 niveles), con su ROM
vintage-about-kblitz = Saitek Kasparov Blitz, con su ROM
vintage-about-kblitza = Saitek Kasparov Blitz (versión inicial), con su ROM
vintage-about-kblitzx = Saitek Kasparov Blitz X, con su ROM
vintage-about-kblitzxa = Saitek Kasparov Blitz X (versión inicial), con su ROM
vintage-about-prisma = Saitek Kasparov Prisma, con su ROM
vintage-about-gk2000a = Saitek Kasparov GK 2000, con su ROM
vintage-about-gk2100 = Saitek Kasparov GK 2100, con su ROM
vintage-about-gk2000 = Saitek Kasparov GK 2000, con su ROM
vintage-about-centurion = Saitek Kasparov Centurion, con su ROM
vintage-about-cougar = Saitek Kasparov Cougar, con su ROM
vintage-about-tatraina = Saitek Turbo Advanced Trainer, con su ROM
vintage-about-tatrain = Saitek Turbo Advanced Trainer, con su ROM
vintage-about-chessac = Saitek Kasparov Chess Academy, con su ROM
vintage-about-schachak = Mephisto Schachakademie, con su ROM
vintage-about-mm6 = Mephisto MM VI, con su ROM
vintage-about-sapphire = Novag Sapphire, con su ROM
vintage-about-sapphire2 = Novag Sapphire II, con su ROM
vintage-about-diamond = Novag Diamond, con su ROM
vintage-about-diamond2 = Novag Diamond II, con su ROM
vintage-about-zircon2 = Novag Zircon II, con su ROM
vintage-about-emerclp = Novag Emerald Classic Plus, con su ROM
vintage-about-obsidian = Novag Obsidian, con su ROM
vintage-about-ivanto = Excalibur Ivan the Terrible, con su ROM
vintage-about-ivant = Excalibur Ivan the Terrible, con su ROM
vintage-about-igor = Excalibur Igor, con su ROM
vintage-about-egrandmas = Excalibur Grandmaster, con su ROM
vintage-about-slegend = CXG Sphinx Legend, con su ROM
vintage-about-kchala = Krypton Challenge, con su ROM
vintage-about-kchal = Krypton Challenge, con su ROM
vintage-about-regency = Krypton Regency, con su ROM
vintage-about-cpchess2 = CXG Computachess II, con su ROM
vintage-about-pchess = CXG Pocketchess, con su ROM
vintage-about-electrio = SciSys Electronic Trio, con su ROM
vintage-about-mk12 = SciSys Kasparov Mk 12, con su ROM
vintage-about-pmicrodx = Chess King Pocket Micro De-Luxe, con su ROM
vintage-about-sdiamond = Novag Star Diamond, con su ROM
vintage-about-ssapphire = Novag Star Sapphire, con su ROM
vintage-about-fcc20 = Tasc The Final ChessCard 2.0 (G65SC02, 5 MHz), con su ROM
vintage-about-fcc36 = Tasc The Final ChessCard 3.6 (G65SC02, 5 MHz), con su ROM
vintage-about-fcc10 = Tasc The Final ChessCard 1.0 (G65SC02, 5 MHz), con su ROM
vintage-about-fcc15 = Tasc The Final ChessCard 1.5 (G65SC02, 5 MHz), con su ROM
vintage-about-sjunior = CXG Sphinx Junior, con su ROM
vintage-about-sroyal = CXG Sphinx Royal, con su ROM
vintage-about-granada = CXG Sphinx Granada, con su ROM
vintage-about-supra = CXG Sphinx Supra, con su ROM
vintage-about-osa_maestroa = Saitek Maestro A1 (Galileo, OSA), con su ROM
vintage-about-osa_maestro = Saitek Maestro D1 (Galileo, OSA), con su ROM
vintage-about-osa_maestroa2 = Saitek Maestro A2 (Galileo, OSA), con su ROM
vintage-about-osa_maestrob1 = Saitek Maestro B1 (Galileo, OSA), con su ROM
vintage-about-osa_maestrob2 = Saitek Maestro B2 (Galileo, OSA), con su ROM
vintage-about-osa_maestrob3 = Saitek Maestro B3 (Galileo, OSA), con su ROM
vintage-about-osa_maestroc1 = Saitek Maestro C1 (Galileo, OSA), con su ROM
vintage-about-osa_maestroc2 = Saitek Maestro C2 (Galileo, OSA), con su ROM
vintage-about-osa_maestroc3 = Saitek Maestro C3 (Galileo, OSA), con su ROM
vintage-about-osa_maestrod2 = Saitek Maestro D2 (Galileo, OSA), con su ROM
vintage-about-osa_maestrodp = Saitek Maestro D+ (Galileo, OSA), con su ROM
vintage-about-osa_maestrodpp = Saitek Maestro D++ (Galileo, OSA), con su ROM
vintage-about-osa_analystb = Saitek Analyst B (Renaissance, OSA), con su ROM
vintage-about-osa_analystc1 = Saitek Analyst C1 (Galileo, OSA), con su ROM
vintage-about-osa_analystc2 = Saitek Analyst C2 (Galileo, OSA), con su ROM
vintage-about-osa_analystc3 = Saitek Analyst C3 (Galileo, OSA), con su ROM
vintage-about-osa_analystd1 = Saitek Analyst D1 (Galileo, OSA), con su ROM
vintage-about-osa_analyst = Saitek Analyst D2 (Galileo, OSA), con su ROM
vintage-about-osa_analystdp = Saitek Analyst D+ (Galileo, OSA), con su ROM
vintage-about-osa_analystdpp = Saitek Analyst D++ (Galileo, OSA), con su ROM
vintage-about-osa_bforce = Saitek Brute Force (Galileo, OSA), con su ROM
vintage-about-osa_sparc = Saitek Kasparov SPARC 518 (Galileo, OSA), con su ROM
vintage-about-osa_sparc512a = Saitek Kasparov SPARC 512A (Galileo, OSA), con su ROM
vintage-about-risc2500 = Saitek RISC 2500 1.04 (ARM2), con su ROM
vintage-about-risc2500a = Saitek RISC 2500 1.03 (ARM2), con su ROM
vintage-about-montreux = Mephisto Montreux (ARM2), con su ROM
vintage-about-chessm31 = Tasc ChessMachine DR (ARM2), The King 2.2, desde su disquete
vintage-about-tascr30 = Tasc R30 King 2.50 (ARM60), con su ROM
vintage-about-tascr30a = Tasc R30 King 2.20 (ARM60), con su ROM
vintage-about-tascr30b = Tasc R30 King 2.23 (ARM60), con su ROM
vintage-about-tascr30g = Tasc R30 Gideon (ARM60), con su ROM
vintage-about-tascr40 = Tasc R40 King 2.50 (ARM60, 40 MHz), con su ROM
vintage-about-tascr40a = Tasc R40 King 2.20 (ARM60, 40 MHz), con su ROM
vintage-about-tascr40b = Tasc R40 King 2.23 (ARM60, 40 MHz), con su ROM
vintage-about-tascr40g = Tasc R40 Gideon (ARM60, 40 MHz), con su ROM
vintage-about-mrisc = Mephisto RISC 1.2 (ARM2), con su ROM
vintage-about-mrisca = Mephisto RISC 1.0 (ARM2), con su ROM
vintage-about-mrisc2 = Mephisto RISC II (ARM2), con su ROM
vintage-about-turochamp = La máquina de papel de Turing y Champernowne: para principiantes

## The time zones' cities, by their IANA names (Europe/Paris: city-europe-paris).
## A language may use its own names for them: Munich, München; Vienna, Vienne, Wien.

city-europe-amsterdam = Ámsterdam
city-europe-andorra = Andorra
city-europe-athens = Atenas
city-atlantic-azores = Azores
city-europe-belgrade = Belgrado
city-europe-berlin = Berlín
city-europe-bratislava = Bratislava
city-europe-brussels = Bruselas
city-europe-bucharest = Bucarest
city-europe-budapest = Budapest
city-atlantic-canary = Canarias
city-europe-chisinau = Chisináu
city-europe-copenhagen = Copenhague
city-europe-dublin = Dublín
city-europe-gibraltar = Gibraltar
city-europe-helsinki = Helsinki
city-europe-istanbul = Estambul
city-europe-kaliningrad = Kaliningrado
city-europe-kyiv = Kiev
city-europe-lisbon = Lisboa
city-europe-ljubljana = Liubliana
city-europe-london = Londres
city-europe-luxembourg = Luxemburgo
city-europe-madrid = Madrid
city-europe-malta = Malta
city-europe-minsk = Minsk
city-europe-monaco = Mónaco
city-europe-moscow = Moscú
city-asia-nicosia = Nicosia
city-europe-oslo = Oslo
city-europe-paris = París
city-europe-podgorica = Podgorica
city-europe-prague = Praga
city-atlantic-reykjavik = Reikiavik
city-europe-riga = Riga
city-europe-rome = Roma
city-europe-samara = Samara
city-europe-sarajevo = Sarajevo
city-europe-skopje = Skopie
city-europe-sofia = Sofía
city-europe-stockholm = Estocolmo
city-europe-tallinn = Tallin
city-europe-tirane = Tirana
city-europe-vienna = Viena
city-europe-vilnius = Vilna
city-europe-warsaw = Varsovia
city-europe-zagreb = Zagreb
city-europe-zurich = Zúrich
city-america-anchorage = Anchorage
city-america-asuncion = Asunción
city-america-bogota = Bogotá
city-america-argentina-buenos-aires = Buenos Aires
city-america-cancun = Cancún
city-america-caracas = Caracas
city-america-chicago = Chicago
city-america-costa-rica = Costa Rica
city-america-denver = Denver
city-america-edmonton = Edmonton
city-america-guatemala = Guatemala
city-america-guayaquil = Guayaquil
city-america-halifax = Halifax
city-america-havana = La Habana
city-america-jamaica = Jamaica
city-america-la-paz = La Paz
city-america-lima = Lima
city-america-los-angeles = Los Ángeles
city-america-mexico-city = Ciudad de México
city-america-montevideo = Montevideo
city-america-new-york = Nueva York
city-america-panama = Panamá
city-america-phoenix = Phoenix
city-america-puerto-rico = Puerto Rico
city-america-regina = Regina
city-america-santiago = Santiago
city-america-santo-domingo = Santo Domingo
city-america-sao-paulo = São Paulo
city-america-st-johns = San Juan de Terranova
city-america-tijuana = Tijuana
city-america-toronto = Toronto
city-america-vancouver = Vancouver
city-america-winnipeg = Winnipeg
city-asia-almaty = Almaty
city-asia-amman = Amán
city-asia-baghdad = Bagdad
city-asia-baku = Bakú
city-asia-bangkok = Bangkok
city-asia-beirut = Beirut
city-asia-colombo = Colombo
city-asia-dhaka = Daca
city-asia-dubai = Dubái
city-asia-ho-chi-minh = Ciudad Ho Chi Minh
city-asia-hong-kong = Hong Kong
city-asia-jakarta = Yakarta
city-asia-jerusalem = Jerusalén
city-asia-kabul = Kabul
city-asia-karachi = Karachi
city-asia-kathmandu = Katmandú
city-asia-kolkata = Calcuta
city-asia-kuala-lumpur = Kuala Lumpur
city-asia-manila = Manila
city-asia-novosibirsk = Novosibirsk
city-asia-qatar = Catar
city-asia-riyadh = Riad
city-asia-seoul = Seúl
city-asia-shanghai = Shanghái
city-asia-singapore = Singapur
city-asia-taipei = Taipéi
city-asia-tashkent = Taskent
city-asia-tbilisi = Tiflis
city-asia-tehran = Teherán
city-asia-tokyo = Tokio
city-asia-ulaanbaatar = Ulán Bator
city-asia-vladivostok = Vladivostok
city-asia-yangon = Rangún
city-asia-yekaterinburg = Ekaterimburgo
city-asia-yerevan = Ereván
city-africa-abidjan = Abiyán
city-africa-accra = Acra
city-australia-adelaide = Adelaida
city-africa-algiers = Argel
city-pacific-auckland = Auckland
city-australia-brisbane = Brisbane
city-africa-cairo = El Cairo
city-africa-casablanca = Casablanca
city-africa-dakar = Dakar
city-australia-darwin = Darwin
city-pacific-fiji = Fiyi
city-australia-hobart = Hobart
city-pacific-honolulu = Honolulu
city-africa-johannesburg = Johannesburgo
city-africa-lagos = Lagos
city-indian-mauritius = Mauricio
city-australia-melbourne = Melbourne
city-africa-nairobi = Nairobi
city-pacific-noumea = Numea
city-australia-perth = Perth
city-indian-reunion = Reunión
city-australia-sydney = Sídney
city-pacific-tahiti = Tahití
city-africa-tunis = Túnez
city-etc-utc = UTC

palette-green = Verde
palette-slate = Pizarra
palette-walnut = Nogal

local-player = Jugador local
player-locked = Termina la actividad
temporary-guest = Sin guardar
player-active = Activo
player-loading = Cargando…

share-title = Enviar a Lichess
share-ask = Preguntar al final
share-always = Siempre
broadcast-sign-in = Permitir la emisión
broadcast-scope = ¿Volver a iniciar sesión y permitir editar estudios de Lichess?
broadcast-live = Emisión en Lichess
broadcast-warning = Quien tenga el enlace podrá ver los nombres y las jugadas.
broadcast-start = Emitir
broadcast-stop = Detener emisión
share-includes = Incluye nombres y notas del tutor
share-enable = ¿Enviar automáticamente las próximas partidas?
share-warning = Quien tenga el enlace podrá leer los nombres y las notas del tutor.
share-confirm = ¿Enviar a Lichess?
share-send = Enviar
share-sending = Enviando…
share-sent = Partida enviada
share-invalid = Elige una partida local terminada.
share-unavailable = No se pudo leer la partida.
share-not-saved = No se pudo guardar la opción de envío.
share-moves = { $n } jugadas
vintage-about-cmking05o = ChessMachine DR The King 0.5 (June) (ARM), con su ROM
vintage-about-cmking05 = ChessMachine DR The King 0.5 (ARM), con su ROM
vintage-about-cmking10 = ChessMachine DR The King 1.0 (ARM), con su ROM
vintage-about-cmking20 = ChessMachine DR The King 2.0 (ARM), con su ROM
vintage-about-cmking220 = ChessMachine DR The King 2.20 (ARM), con su ROM
vintage-about-cmking254 = ChessMachine DR The King 2.54 (ARM), con su ROM
vintage-about-cmtking220 = ChessMachine DR The King 2.20 Tasc R30 (ARM), con su ROM
vintage-about-cmtking223 = ChessMachine DR The King 2.23 Tasc R30 (ARM), con su ROM
vintage-about-cmtking250 = ChessMachine DR The King 2.50 Tasc R30 (ARM), con su ROM
vintage-about-cmsrisc103 = ChessMachine DR The King 1.99 Saitek RISC 2500 1.03 (ARM), con su ROM
vintage-about-cmsrisc104 = ChessMachine DR The King 1.99 Saitek RISC 2500 1.04 (ARM), con su ROM
vintage-about-cmmontreux = ChessMachine DR The King 2.1 Mephisto Montreux (ARM), con su ROM
vintage-about-cmmrisc0 = ChessMachine DR Rebel 0.20 Mephisto RISC 1.0 (ARM), con su ROM
vintage-about-cmmrisc1 = ChessMachine DR Rebel 0.21 Mephisto RISC 1.2 (ARM), con su ROM
vintage-about-cmmrisc2 = ChessMachine DR Rebel 2.31 Mephisto RISC II (ARM), con su ROM
vintage-about-cmgideon17 = ChessMachine DR Gideon 1.7 (ARM), con su ROM
vintage-about-cmgideon21 = ChessMachine DR Gideon 2.1 (ARM), con su ROM
vintage-about-cmgide21n = ChessMachine DR Gideon 2.1+ (1 MiB) (ARM), con su ROM
vintage-about-cmgideon30 = ChessMachine DR Gideon 3.0 (ARM), con su ROM
vintage-about-cmgideon31 = ChessMachine DR Gideon 3.1 Madrid (ARM), con su ROM
vintage-about-c7010 = Videopac C7010 Chess Module (Z80), con su ROM
vintage-about-vicsarg2 = VIC-20 Sargon II (6502), con su ROM
vintage-about-a8chess = Atari 800 Chess (6502), con su ROM
vintage-about-a8comp = Atari 800 Computer Chess (6502), con su ROM
vintage-about-schach = Channel F Schach (F8), con su ROM
vintage-about-zx1k = ZX81 1K ZX Chess (Z80), con su ROM
vintage-about-zx1ks = ZX81 1K ZX Chess (Sinclair) (Z80), con su ROM
vintage-about-supchesss = ZX81 Super Chess (Softsync) (Z80), con su ROM
vintage-about-supchess = ZX81 Super Chess (Z80), con su ROM
vintage-about-aqchess = Aquarius Chess (Z80), con su ROM
vintage-about-zxchess1 = ZX81 ZX Chess I (Z80), con su ROM
vintage-about-zxchess2i = ZX81 ZX Chess II (I.P.S.) (Z80), con su ROM
vintage-about-zxchess2im = ZX81 ZX Chess II (Improved) (Z80), con su ROM
vintage-about-zxchess2 = ZX81 ZX Chess II (Z80), con su ROM
vintage-about-zxchess = ZX81 Chess (Z80), con su ROM
vintage-about-zxchessmg = ZX81 Chess (Mikro-Gen) (Z80), con su ROM
vintage-about-zxchessmgo = ZX81 Chess (Orange) (Z80), con su ROM
vintage-about-zxchesstx = ZX81 Chess (Timex) (Z80), con su ROM
vintage-about-zxchessty = ZX81 Chess (Typed) (Z80), con su ROM
vintage-about-spechess = ZX Spectrum Chess (Z80), con su ROM
vintage-about-m5chess = Sord M5 Masterchess (Z80), con su ROM
vintage-about-msxchess = MSX Computer Chess (Z80), con su ROM
vintage-about-segachss = Master System Sega Chess (Z80), con su ROM
vintage-about-comchess = Atari 2600 Computer Chess (prototype) (6502), con su ROM
vintage-about-videochs = Atari 2600 Video Chess (6502), con su ROM
vintage-about-videochse = Atari 2600 Video Chess (PAL) (6502), con su ROM
vintage-about-videochse1 = Atari 2600 Video Chess (PAL, set 2) (6502), con su ROM
