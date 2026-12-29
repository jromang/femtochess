// The same typefaces as the touchscreen, with the printed page's own scale.
#let ink = rgb("#102a35")
#let teal = rgb("#00655d")
#let fog = rgb("#eaf5f2")
#let gold = rgb("#ecac40")
#let mono = "DejaVu Sans Mono"
#let site = "https://jromang.github.io/femtochess/"
#let installer = link(site)[jromang.github.io/femtochess/]

#let manual(code, title, body) = {
  set document(title: "FemtoChess · " + title, author: "FemtoChess")
  set text(font: "Noto Sans", size: 12pt, fill: ink, lang: code)
  set par(leading: 0.74em, spacing: 0.9em)
  set page(
    paper: "a4",
    margin: (x: 18mm, top: 31mm, bottom: 25mm),
    header: [
      #grid(columns: (7mm, 1fr, auto), align: horizon,
        image("../logo/femtochess-small.svg", width: 6mm),
        text(size: 14pt, weight: 700)[FemtoChess],
        text(size: 10pt, fill: teal, weight: 600)[#title  /  #upper(code)],
      )
      #v(1mm)
      #line(length: 100%, stroke: 0.65pt + teal)
    ],
    footer: [
      #line(length: 100%, stroke: 0.5pt + teal)
      #v(1mm)
      #text(font: mono, size: 9pt, fill: teal)[
        CoreP4X  ·  v#sys.inputs.version #h(1fr) #context counter(page).display("01 / 01", both: true)
      ]
    ],
  )
  show link: it => text(fill: teal, weight: 600, underline(it))
  show heading.where(level: 1): it => {
    block(above: 0pt, below: 6mm, text(size: 26pt, weight: 700, it.body))
  }
  show heading.where(level: 2): it => {
    block(above: 7mm, below: 2.8mm, text(size: 15pt, fill: teal, weight: 700, it.body))
  }
  body
}

#let lead(body) = block(above: 0pt, below: 7mm, text(size: 14pt, body))

#let note(body) = block(
  fill: fog, stroke: (left: 3pt + gold), width: 100%, inset: 4mm,
  above: 5mm, below: 3mm, breakable: false, body,
)

#let screen(id, alt, body) = block(
  above: 4mm, below: 4mm, breakable: false,
  grid(columns: (62mm, 1fr), gutter: 7mm, align: horizon,
    image(sys.inputs.images + "/" + id + ".png", width: 100%, alt: alt),
    body,
  ),
)

#let step(n, title, body) = block(
  above: 9mm, below: 5mm, breakable: false,
  grid(columns: (10mm, 1fr), gutter: 4mm,
    circle(radius: 5mm, fill: teal, align(center + horizon, text(fill: white, weight: 700, str(n)))),
    [#text(size: 15pt, weight: 700)[#title] #parbreak() #body],
  ),
)

#let licence(body) = {
  v(1fr)
  text(size: 9pt)[#link("https://github.com/jromang/femtochess/blob/main/LICENSE")[FemtoChess · GPL-3.0-or-later] #h(2mm) #body]
}
