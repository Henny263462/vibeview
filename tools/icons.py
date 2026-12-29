import re
import sys
from pathlib import Path

NAMES = """
arrow=move-up-right back=arrow-left check=check circle=circle copy=copy down=chevron-down download=download eraser=eraser folder=folder
gear=settings hand=hand hash=hash home=house image=image info=info lasso=lasso left=chevron-left line=minus lock=lock marker=highlighter
max=square menu=menu min=minus minus=minus more=ellipsis page=file pdf=file-type pen=pen-tool plus=plus print=printer rect=square redo=redo-2
restore=copy right=chevron-right search=search select=mouse-pointer-2 shapes=shapes side=panel-left sun=sun moon=moon text=type trash=trash-2
triangle=triangle undo=undo-2 unlock=lock-open up=chevron-up warn=triangle-alert x=x zoom=zoom-in fit=maximize sync=refresh-cw save=save
sign=signature date=calendar stamp=stamp pages=files left-turn=rotate-ccw right-turn=rotate-cw blank=file-plus insert=file-input extract=file-output
note=notebook-pen veil=eye-off scan=scan-text seal=badge-check send=send edit=pencil-line keys=keyboard mail=mail user=user server=server
shield=shield-check alert=shield-alert clock=clock
"""

source, target = Path(sys.argv[1]), Path(__file__).resolve().parent.parent / "crates/app/assets/icons"
missing = []
for pair in NAMES.split():
    name, lucide = pair.split("=")
    file = source / f"{lucide}.svg"
    if not file.exists():
        missing.append(lucide)
        continue
    text = file.read_text(encoding="utf-8")
    body = re.sub(r"\s+", " ", re.search(r"<svg.*?>(.*)</svg>", text, re.S).group(1)).strip().replace(" />", "/>").replace("> <", "><")
    head = '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">'
    (target / f"{name}.svg").write_text(f"{head}{body}</svg>\n", encoding="utf-8", newline="\n")
print("fehlt:", missing)
