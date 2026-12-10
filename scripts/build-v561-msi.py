"""Build the V5.6.1 per-user Windows program installer with CPython 3.12."""

import argparse
import msilib
from msilib import schema, sequence
from pathlib import Path
import tempfile
import shutil
import subprocess
import tomllib
import uuid


PROGRAMS = (
    "nai-v561-voice-workbench.exe",
)
PRODUCT = uuid.UUID("60695bba-9018-49dc-8ab4-c72511679e69")


def guid(value):
    return "{" + str(uuid.uuid5(PRODUCT, value)).upper() + "}"


class DownloadCabinet(msilib.CAB):
    def commit(self, db):
        with tempfile.TemporaryDirectory(prefix="nai-lzx-") as staging:
            directory = Path(staging)
            directives = [
                ".OPTION EXPLICIT",
                ".Set Cabinet=ON",
                ".Set Compress=ON",
                ".Set CompressionType=LZX",
                ".Set CompressionMemory=21",
                ".Set MaxDiskSize=0",
                ".Set DiskDirectoryTemplate=.",
                f".Set CabinetNameTemplate={self.name}",
            ]
            for index, (source, logical) in enumerate(self.files):
                staged = f"input-{index}.bin"
                shutil.copyfile(source, directory / staged)
                directives.append(f'"{staged}" "{logical}"')
            (directory / "cabinet.ddf").write_text(
                "\n".join(directives) + "\n", encoding="ascii"
            )
            result = subprocess.run(
                ["makecab.exe", "/V0", "/F", "cabinet.ddf"],
                cwd=directory,
                stdout=subprocess.PIPE,
                stderr=subprocess.STDOUT,
            )
            if result.returncode:
                detail = result.stdout[-4096:].decode(errors="replace")
                raise RuntimeError(f"LZX cabinet creation failed: {detail}")
            cabinet = directory / self.name
            if not cabinet.is_file():
                raise FileNotFoundError(cabinet)
            msilib.add_data(db, "Media", [(1, self.index, None, "#" + self.name, None, None)])
            msilib.add_stream(db, self.name, str(cabinet))
            db.Commit()


def build(runtime, output, compression="lzx"):
    programs = list(enumerate(PROGRAMS))
    for _, program in programs:
        if not (runtime / program).is_file():
            raise FileNotFoundError(runtime / program)
    version_file = Path(__file__).resolve().parents[1] / "apps/workbench-desktop/Cargo.toml"
    with version_file.open("rb") as file:
        version = tomllib.load(file)["package"]["version"]

    product = "nai Workbench"
    namespace = "voice/"
    db = msilib.init_database(str(output), schema, product, guid(namespace + version), version, "nai")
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

    cabinet_type = DownloadCabinet if compression == "lzx" else msilib.CAB
    cab = cabinet_type("nai.cab")
    root = msilib.Directory(db, cab, None, str(runtime), "TARGETDIR", "SourceDir")
    local = msilib.Directory(db, cab, root, ".", "LocalAppDataFolder", ".")
    destination = msilib.Directory(db, cab, local, ".", "INSTALLDIR", "NAIVOICE|nai-v561-voice-programs")
    msilib.Directory(db, cab, root, ".", "ProgramMenuFolder", ".")
    feature = msilib.Feature(db, "Workbench", product, None, 1)
    feature.set_current()
    for index, program in programs:
        component = f"Program{index}"
        destination.start_component(component, flags=0, keyfile=program, uuid=guid(namespace + component))
        destination.add_file(program)

    msilib.add_data(db, "Shortcut", [(
        "WorkbenchShortcut", "ProgramMenuFolder",
        "NAIVOICE|nai Workbench",
        "Program0", feature.id, None, "nai local workbench", None, None, None,
        None, "INSTALLDIR",
    )])
    cab.commit(db)
    db.Commit()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("runtime", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--compression", choices=("lzx", "legacy"), default="lzx")
    args = parser.parse_args()
    output = args.output.resolve()
    if output.exists():
        raise FileExistsError(output)
    with tempfile.TemporaryDirectory(prefix="nai-msi-", dir=output.parent) as staging:
        package = Path(staging) / output.name
        build(args.runtime.resolve(strict=True), package, args.compression)
        package.rename(output)
