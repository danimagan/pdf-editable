#!/usr/bin/env python3
"""Reúne en recursos/LICENCIAS-DE-TERCEROS.txt las licencias de lo que va dentro de la app: las bibliotecas de Rust que
se usan en Windows, PDFium y los modelos de PaddleOCR. Antes hay que descargarlos con recursos.sh win-x64.
"""
import html
import json
import pathlib
import re
import subprocess

RAIZ = pathlib.Path(__file__).resolve().parent.parent
ES_LICENCIA = re.compile(r"(?i)^(licen[cs]e|copying|copyright|notice|unlicense)")


def bibliotecas():
    """Las que acaban dentro de los ejecutables, sin las que solo sirven para compilar o probar."""
    def cargo(*args):
        return subprocess.run(["cargo", *args, "--locked"], cwd=RAIZ, stdout=subprocess.PIPE, check=True, encoding="utf-8").stdout

    arbol = cargo("tree", "--target", "x86_64-pc-windows-msvc", "--edges", "normal,no-proc-macro", "--prefix", "none", "--format", "{p}",
                  "-p", "pdf-editable", "-p", "pdf-editable-app")
    dentro = {tuple(linea.split()[:2]) for linea in arbol.splitlines() if linea.strip()}
    todas = json.loads(cargo("metadata", "--format-version", "1"))["packages"]
    return sorted((p for p in todas if p["source"] and (p["name"], "v" + p["version"]) in dentro), key=lambda p: (p["name"], p["version"]))


def textos(carpeta):
    for f in sorted(carpeta.iterdir()):
        if f.is_file() and ES_LICENCIA.match(f.name):
            yield f.read_text("utf-8", "replace").replace("\r\n", "\n").strip()


def sin_html(f):
    """El texto de una licencia. PDFium trae alguna en HTML: sin las etiquetas, para leerla en el Bloc de notas."""
    t = f.read_text("utf-8", "replace")
    if f.suffix == ".html":
        t = html.unescape(re.sub(r"(?s)<(head|style|script)\b.*?</\1>|<!--.*?-->|<[^>]+>", "", t))
        t = re.sub(r"\n\s*\n\s*\n", "\n\n", t)
    return t.strip()


def main():
    pdfium = RAIZ / "recursos/win-x64"
    cuales = [("PDFium", "https://pdfium.googlesource.com/pdfium/", [*textos(pdfium), *(
        f"{f.stem}\n\n{sin_html(f)}" for f in sorted((pdfium / "licenses").iterdir()))]),
             ("PaddleOCR, modelos PP-OCRv5 (Apache-2.0)", "https://github.com/PaddlePaddle/PaddleOCR", [(pdfium / "PaddleOCR-LICENSE").read_text("utf-8").strip()]),
             ("Rust, biblioteca estándar (MIT OR Apache-2.0)", "https://github.com/rust-lang/rust", [])]
    for p in bibliotecas():
        web = p["repository"] or p["homepage"] or f"https://crates.io/crates/{p['name']}"
        cuales.append((f"{p['name']} {p['version']} ({p['license'] or 'licencia propia'})", web, list(textos(pathlib.Path(p["manifest_path"]).parent))))
    # Muchas comparten el mismo texto: se escribe una vez, con la lista de las que lo usan
    por_texto = {}
    for nombre, _, suyos in cuales:
        for t in suyos:
            por_texto.setdefault(t, []).append(nombre)
    raya = "\n\n" + "=" * 100 + "\n\n"
    partes = ["PDF Editable usa estas bibliotecas, cada una con su licencia. Los textos van detrás de la lista.\n\n"
              + "\n".join(f"- {n}: {w}" for n, w, _ in cuales)]
    partes += [", ".join(quienes) + "\n\n" + t for t, quienes in por_texto.items()]
    destino = RAIZ / "recursos/LICENCIAS-DE-TERCEROS.txt"
    # Con BOM y saltos de Windows, para el Bloc de notas
    destino.write_bytes(("\ufeff" + raya.join(partes) + "\n").replace("\n", "\r\n").encode())
    print(f"{len(cuales)} bibliotecas, {sum(not s for _, _, s in cuales)} sin archivo de licencia, {len(por_texto)} textos")


if __name__ == "__main__":
    main()
