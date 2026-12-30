#import "layout.typ": *
#show: manual.with("es", "Guía rápida")

= Preparar el tablero
#lead[Si ya ha instalado FemtoChess y tiene la tarjeta preparada, pase al paso 3. Puede jugar en local sin conexión a Internet.]

#step(1, [Reúna el material])[
  Necesitará un CoreP4X, un cable USB-C de datos, un tablero electrónico compatible con su cable USB, una tarjeta microSD en formato FAT32 o exFAT y un lector de tarjetas. El tablero, la tarjeta y los cables se venden por separado.

  El módulo C6 proporciona Wi-Fi y Bluetooth. Para usar la red por cable, conecte un cable de red al puerto Ethernet.
]
#step(2, [Instale el programa y prepare la tarjeta])[
  Abra #installer en Chrome o Edge en el ordenador. Conecte el CoreP4X por el puerto *USB-C de depuración*. Inicie la instalación de FemtoChess y seleccione el puerto serie.

  Inserte la tarjeta en el lector del ordenador. Elija los motores, los libros de aperturas y las voces en el instalador. Seleccione la carpeta raíz de la tarjeta y espere a que termine la copia antes de expulsarla.
]
#step(3, [Conecte el tablero])[
  Con el CoreP4X apagado, inserte la tarjeta. Conecte el tablero al puerto *USB-A host* y alimente el CoreP4X por USB-C. Espere a que aparezca la pantalla de inicio. El primer análisis de una colección grande puede tardar un poco.
]
#note[*¿Ya lo usa?* Una reinstalación por USB borra los ajustes. Para actualizar, vaya a *Ajustes → Actualizaciones*. Antes de reinstalar, guarde una copia de las partidas y los ajustes.]

#pagebreak()
= Jugar la primera partida
#lead[Coloque las piezas en la posición inicial con las blancas de su lado para jugar con ellas. Para jugar con negras, gire la posición completa.]

#screen("engine-move", "Las negras mueven el peón de e7 a e6.")[
  == Hacer las dos jugadas
  Mueva en el tablero y espere la respuesta. Aquí ha jugado *e4* y Turochamp responde *e6*. Mueva el peón negro de e7 a e6. La flecha indica el recorrido. En los tableros con luces se iluminan ambas casillas.
]
#screen("fix-the-board", "Devuelva el caballo blanco de d5 a g1.")[
  == Corregir la posición
  Siga las instrucciones junto al diagrama. Aquí hay que dejar libre d5 y devolver el caballo blanco a g1. La partida continúa cuando las piezas están en su sitio. En local, los relojes se detienen durante la corrección.
]
== Deshacer una jugada
Mientras se muestra la respuesta, pulse *Deshacer mi jugada*. Si vuelve a ser su turno, pulse *Deshacer* y siga las indicaciones. También puede restablecer una posición anterior de la partida en el tablero.

#note[*Vigile el reloj.* En local puede ejecutar la respuesta antes de que su reloj vuelva a correr. En línea, su tiempo puede estar corriendo ya. Desconectar el tablero no detiene la partida en línea.]

#pagebreak()
= Elegir cómo jugar
#screen("new-game", "Partida con Turochamp seleccionado en Retro.")[
  == Nueva partida
  Pulse *Jugar* al inicio o *Nueva partida* durante el juego. Ajuste el Elo de *Maia* con − y +, elija *Gaia* para un rival más fuerte o una máquina *Retro*. *Dúo* permite jugar a dos personas. Elija color o el círculo bicolor para sortearlo y pulse *Empezar*.
]
== Ajustar el reloj o partir de un diagrama
Con Maia o Gaia, pulse *Reloj*. En 15+10, cada bando empieza con 15 minutos y gana 10 segundos por jugada. Elija *Otro* para definir un ritmo propio. Algunas máquinas clásicas tienen sus propios niveles.

Para partir de un diagrama, elija *Posición*. Coloque las piezas en el tablero, indique a quién le toca mover y revise los derechos de enroque en la pantalla.

== Jugar con una aplicación móvil
Abra *App del móvil*. Desde una aplicación compatible, busque un DGT Pegasus por Bluetooth LE. La aplicación dirige la partida y usted mueve las piezas en el tablero.

== Jugar en Lichess
Para usar Wi-Fi, escanee el código en *Ajustes → Wi-Fi*. Conecte el móvil a la misma red. Elija *En línea*, escanee el código de acceso y autorice a FemtoChess en Lichess. Busque una partida, acepte un reto o juegue contra el ordenador.

#note[En línea se desactivan las pistas del motor y el tutor. Mantenga la conexión y reproduzca enseguida las jugadas del rival.]

#pagebreak()
= Ajustes y soluciones
== Órdenes en el tablero
En la posición inicial, añada una dama negra en una casilla de a3 a h3 para elegir uno de los ocho primeros libros de aperturas. Compruebe el nombre en pantalla y retire la dama adicional. También puede elegir el libro en *Ajustes*.

== Sonido y voz
En *Ajustes → Sonidos*, elija el volumen y una voz de la tarjeta. Escuche ambos bandos, solo al rival o juegue en silencio. Con *Órdenes de voz* puede hacer preguntas en voz alta. Con el tablero conectado, haga las jugadas con las piezas.

== El tablero no aparece
Compruebe la alimentación del tablero y el cable USB de datos. Vuelva a conectarlo al puerto USB-A. Espere a que se establezca la conexión y coloque las piezas indicadas en pantalla. Si se interrumpió una partida local, elija reanudarla y restablezca la posición.

== El móvil no abre FemtoChess Web
Use la misma red privada de confianza en ambos dispositivos. Active el servicio en *Ajustes → FemtoChess Web*. Escanee el código QR o introduzca la dirección que aparece y el PIN de diez caracteres. Mantenga la pestaña abierta. Para vincular otro navegador, desactive y vuelva a activar el servicio.

== Guardar partidas y actualizar
Las partidas se guardan en la tarjeta en formato PGN. Cópielas antes de cambiar de tarjeta. Con la alimentación y la red conectadas, abra *Ajustes → Actualizaciones*. Revise las versiones del firmware y los archivos de la tarjeta y confirme su selección.

#note[Ayuda y tableros compatibles · #link(site + "docs/")[Documentación de FemtoChess]]
#licence[Los motores, libros y voces tienen sus propias licencias.]
