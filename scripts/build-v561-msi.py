"""Build the V5.6.1 per-user Windows program installer with CPython 3.12."""

import argparse
import msilib
from msilib import schema, sequence
from pathlib import Path
import tempfile
import tomllib
import uuid


PROGRAMS = (
    "nai-v561-voice-workbench.exe",
    "v561_live_control.exe",
    "nai-v561-stream-audio-output.exe",
)
PRODUCT = uuid.UUID("60695bba-9018-49dc-8ab4-c72511679e69")


def guid(value):
    return "{" + str(uuid.uuid5(PRODUCT, value)).upper() + "}"


def build(runtime, output):
    for program in PROGRAMS:
        if not (runtime / program).is_file():
            raise FileNotFoundError(runtime / program)
    version_file = Path(__file__).resolve().parents[1] / "apps/workbench-desktop/Cargo.toml"
    with version_file.open("rb") as file:
        version = tomllib.load(file)["package"]["version"]

    db = msilib.init_database(str(output), schema, "nai AV Workbench", guid(version), version, "nai")
    summary = db.GetSummaryInformation(2)
    summary.SetProperty(msilib.PID_WORDCOUNT, 2 | 8)  # Compressed media, per-user privileges.
    summary.SetProperty(msilib.PID_PAGECOUNT, 400)
    summary.Persist()
    for table in ("InstallExecuteSequence", "AdminExecuteSequence", "AdvtExecuteSequence"):
        msilib.add_data(db, table, getattr(sequence, table))
    msilib.add_data(db, "InstallUISequence", [
        ("CostInitialize", None, 800), ("FileCost", None, 900),
        ("CostFinalize", None, 1000), ("ExecuteAction", None, 1300),
    ])
    msilib.add_data(db, "Property", [("ARPNOMODIFY", "1")])
    msilib.add_data(db, "LaunchCondition", [
        ("NOT ALLUSERS", "Install nai AV Workbench for the current user only."),
    ])

    cab = msilib.CAB("nai.cab")
    root = msilib.Directory(db, cab, None, str(runtime), "TARGETDIR", "SourceDir")
    local = msilib.Directory(db, cab, root, ".", "LocalAppDataFolder", ".")
    destination = msilib.Directory(db, cab, local, ".", "INSTALLDIR", "NAIV561|nai-v561-programs")
    msilib.Directory(db, cab, root, ".", "ProgramMenuFolder", ".")
    feature = msilib.Feature(db, "Workbench", "nai AV Workbench", None, 1)
    feature.set_current()
    for index, program in enumerate(PROGRAMS):
        component = f"Program{index}"
        destination.start_component(component, flags=0, keyfile=program, uuid=guid(component))
        destination.add_file(program)

    msilib.add_data(db, "Shortcut", [(
        "WorkbenchShortcut", "ProgramMenuFolder", "NAIV561|nai V5.6.1 Workbench",
        "Program0", feature.id, None, "nai local AV workbench", None, None, None,
        None, "INSTALLDIR",
    )])
    cab.commit(db)
    db.Commit()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("runtime", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    output = args.output.resolve()
    if output.exists():
        raise FileExistsError(output)
    with tempfile.TemporaryDirectory(prefix="nai-msi-", dir=output.parent) as staging:
        package = Path(staging) / output.name
        build(args.runtime.resolve(strict=True), package)
        package.rename(output)
