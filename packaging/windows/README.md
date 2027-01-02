# Windows MSI

Сборка MSI для Windows `amd64` и `arm64` через WiX Toolset v5 (`wix build`, .NET tool).

## Файлы

- `build-msi.ps1` — собирает MSI из готовой staging-папки.
- `install-wix.ps1` — находит `wix` v5 в `PATH` либо ставит WiX `5.0.2` во временную папку через `dotnet tool install wix --tool-path`.
- `RustyClam.wxs` — шаблон WiX v5.

## Вызов

```powershell
./packaging/windows/build-msi.ps1 `
  -StagingDir .\staging `
  -OutputDir .\dist `
  -Version 0.1.0 `
  -Arch amd64
```

Для ARM64:

```powershell
./packaging/windows/build-msi.ps1 `
  -StagingDir .\staging `
  -OutputDir .\dist `
  -Version 0.1.0 `
  -Arch arm64
```

Необязательный `-Icon` принимает только `.ico`:

```powershell
./packaging/windows/build-msi.ps1 `
  -StagingDir .\staging `
  -OutputDir .\dist `
  -Version 0.1.0 `
  -Arch amd64 `
  -Icon .\assets\icons\rustyclam.ico
```

Результат: `RustyClam-<Version>-<Arch>.msi`, например `RustyClam-0.1.0-amd64.msi` или `RustyClam-0.1.0-arm64.msi`.

## Что попадает в MSI

- Установка per-machine в `C:\Program Files\RustyClam`.
- Все файлы и подпапки из `StagingDir` рекурсивно (включая все DLL ClamAV, `libclammspack.dll`, `libclamunrar*.dll`, `freshclam.exe`, `certs\`, `conf_examples\` и лицензии).
- Ярлык «RustyClam» в общем меню «Пуск» на `rustyclam.exe`.
- `UpgradeCode`: `1FC8B569-5B26-43C4-8633-59FD5241343E`; `ProductCode` генерируется заново при каждой сборке.
- Major upgrade с заменой предыдущей версии и запретом отката на более старую.
- Удаление файлов, ярлыка, папок `certs`, `conf_examples` и `C:\Program Files\RustyClam` при деинсталляции.
- PATH не изменяется.

## Требования

- Windows с PowerShell 7 (`pwsh`) или Windows PowerShell 5.1.
- .NET runtime 6+ в `PATH` (`dotnet`), если `wix` v5 ещё не установлен. На `windows-latest` и `windows-11-arm` он предустановлен.
- `-Version` — только числовая версия `MAJOR.MINOR.PATCH` (`major < 256`, `minor < 256`, `patch < 65536`), потому что Windows Installer не принимает prerelease/build-суффиксы в `ProductVersion`.
