#!/usr/bin/env python3
"""Impide publicar documentos o datos personales. No escribe nunca el dato encontrado, solo dónde está.

    control_privacidad.py indice     lo que va a entrar en el próximo commit (hook pre-commit)
    control_privacidad.py historial  todos los commits: archivos, mensajes y autores (hook pre-push y CI)
    control_privacidad.py probar     comprueba que el propio control detecta cada caso

Solo se admiten los PDF de tests/corpus y las capturas de docs/capturas que estén en el SHA256SUMS de su carpeta, y ningún
otro archivo binario.
"""
import hashlib
import re
import subprocess
import sys

CORPUS = "tests/corpus/"
CAPTURAS = "docs/capturas/"
LISTAS = [CORPUS + "SHA256SUMS", CAPTURAS + "SHA256SUMS"]
AUTOR = "2649530+danimagan@users.noreply.github.com"
# Además del autor: GitHub (commits hechos en la web) y la firma de coautoría
CORREOS = re.compile(r"(?i)@(?:users\.noreply\.github\.com|example\.(?:com|org))$|^noreply@(?:github|anthropic)\.com$")

# Los datos inventados van con ceros: 00000000T, X0000000T, ES00 0000…, 900 000 000
REGLAS = {
    "ruta personal": r"(?i)/home/(?!runner\b)[a-z]\w*|[a-z]:[\\/]+users[\\/]+(?!runner)\w+|/mnt/[a-z]/users/\w+",
    "DNI o NIE": r"\b(?!0{8})\d{8}[ -]?[A-HJ-NP-TV-Z]\b|\b[XYZ][ -]?(?!0{7})\d{7}[ -]?[A-HJ-NP-TV-Z]\b",
    "IBAN": r"\bES(?!00)\d{2}(?:[ -]?\d{4}){5}\b",
    "teléfono": r"(?<![\w.,+-])(?:\+34 ?)?[6789]\d{2}(?: \d{3} \d{3}| \d{2} \d{2} \d{2})(?![\w.,])(?<!900 000 000)",
    "clave o token": r"BEGIN [A-Z ]*PRIVATE KEY|\bgh[pousr]_\w{30}|github_pat_\w{20}|minisign encrypted secret ke[y]|\bsk-ant-\w",
}
REGLAS = {nombre: re.compile(r) for nombre, r in REGLAS.items()}
CORREO = re.compile(r"[\w.+-]+@[\w-]+(?:\.[\w-]+)*\.[A-Za-z]{2,}")


def git(*args, entrada=None):
    return subprocess.run(["git", *args], input=entrada, stdout=subprocess.PIPE, check=True).stdout


def revisar_texto(texto):
    """Pares (número de línea, qué se ha encontrado)."""
    for n, linea in enumerate(texto.splitlines(), 1):
        for nombre, regla in REGLAS.items():
            if regla.search(linea):
                yield n, nombre
        if any(not CORREOS.search(c) for c in CORREO.findall(linea)):
            yield n, "correo"


def revisar_archivo(ruta, datos, permitidos):
    if ruta.lower().endswith(".pdf") or b"%PDF-" in datos[:1024]:
        if not ruta.startswith(CORPUS) or hashlib.sha256(datos).hexdigest() not in permitidos:
            yield f"{ruta}: PDF que no es de los inventados de {CORPUS}SHA256SUMS"
        return
    if ruta.startswith(CAPTURAS) and ruta.endswith(".png"):
        if hashlib.sha256(datos).hexdigest() not in permitidos:
            yield f"{ruta}: captura que no está en {CAPTURAS}SHA256SUMS"
        return
    if b"\0" in datos:
        yield f"{ruta}: archivo binario no permitido"
        return
    for n, que in revisar_texto(ruta + "\n" + datos.decode("utf-8", "replace")):
        yield f"{ruta}:{max(n - 1, 1)}: {que}"


def sumas(datos):
    return {linea.split()[0] for linea in datos.decode().splitlines() if linea.strip()}


def indice():
    rutas = [r for r in git("ls-files", "-z").decode().split("\0") if r]
    permitidos = set().union(*(sumas(git("show", f":{r}")) for r in LISTAS if r in rutas))
    for ruta in rutas:
        yield from revisar_archivo(ruta, git("show", f":{ruta}"), permitidos)
    correo = git("config", "user.email").decode().strip()
    if correo != AUTOR:
        yield "git config user.email no es la dirección anónima"


def historial():
    permitidos = set()
    for lista in LISTAS:
        # Sin los commits que la borran
        for commit in git("log", "--all", "--diff-filter=d", "--format=%H", "--", lista).decode().split():
            permitidos |= sumas(git("show", f"{commit}:{lista}"))
    for linea in git("rev-list", "--objects", "--all").decode().splitlines():
        oid, _, ruta = linea.partition(" ")
        if ruta and git("cat-file", "-t", oid).strip() == b"blob":
            for fallo in revisar_archivo(ruta, git("cat-file", "blob", oid), permitidos):
                yield f"{oid[:8]} {fallo}"
    for commit in git("rev-list", "--all").decode().split():
        *correos, mensaje = git("show", "-s", "--format=%ae%x00%ce%x00%B", commit).decode().split("\0", 2)
        if any(not CORREOS.search(c) for c in correos):
            yield f"{commit[:8]}: el autor no usa una dirección anónima"
        for _, que in revisar_texto(mensaje):
            yield f"{commit[:8]}: {que} en el mensaje"
    for etiqueta in git("for-each-ref", "--format=%(taggeremail)", "refs/tags").decode().split():
        if not CORREOS.search(etiqueta.strip("<>")):
            yield "una etiqueta no usa una dirección anónima"


def probar():
    # A trozos, para que este archivo no se detecte a sí mismo
    malos = ["/ho" + "me/pepe/x", "C:" + r"\Users\pepe", "/mnt/" + "c/Users/pepe", "1234" + "5678Z", "X123" + "4567L",
             "ES12 3456 " + "7890 1234 5678 9012", "612 " + "345 678", "pepe" + "@correo.es", "ghp_" + "a" * 36, "BEGIN " + "PRIVATE KEY"]
    buenos = ["/home/runner/x", "00000000T", "X0000000T", "ES00 0000 0000 0000 0000 0000", "900 000 000", "pruebas@example.com", AUTOR,
              "noreply@anthropic.com", "1.204 m³", "~/proyecto"]
    for t in malos:
        if not list(revisar_texto(t)):
            yield f"no detecta el caso {malos.index(t)}"
    for t in buenos:
        if list(revisar_texto(t)):
            yield f"falsa alarma con «{t}»"
    for ruta, datos in [("otro.pdf", b"%PDF-1.7"), (CORPUS + "otro.pdf", b"%PDF-1.7"), ("otro.txt", b"%PDF-1.7"), ("foto.jpg", b"\xff\xd8\0"),
                        ("otra.png", b"\x89PNG\0"), (CAPTURAS + "otra.png", b"\x89PNG\0")]:
        if not list(revisar_archivo(ruta, datos, set())):
            yield f"deja pasar {ruta}"


if __name__ == "__main__":
    modos = {"indice": indice, "historial": historial, "probar": probar}
    if len(sys.argv) != 2 or sys.argv[1] not in modos:
        sys.exit(__doc__)
    fallos = list(modos[sys.argv[1]]())
    for f in fallos:
        print(f"❌ {f}")
    if fallos:
        sys.exit(1)
    print(f"✅ Control de privacidad ({sys.argv[1]}): nada que objetar")
