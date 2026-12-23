; Instalador de APOLO para Windows (Inno Setup 7).
; Compilar desde Linux con:
;   wine ".../Inno Setup 7/ISCC.exe" "$(winepath -w windows/installer.iss)"
; Antes hay que tener en dist/APOLO-2.0-x86_64.exe y en dist/windows-deps
; yt-dlp.exe, ffmpeg.exe y ffprobe.exe (windows/fetch-deps.sh los descarga).

#define MyAppName "APOLO"
#define MyAppVersion "2.3.0"
#define MyAppPublisher "APOLO"
#define MyAppExeName "APOLO.exe"

[Setup]
AppId={{0EF0A810-3EE7-4A5B-965C-02A61F3ED4D4}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppVerName={#MyAppName} {#MyAppVersion}
AppPublisher={#MyAppPublisher}
DefaultDirName={localappdata}\Programs\APOLO
DefaultGroupName=APOLO
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
; yt-dlp y APOLO necesitan Windows 10 o posterior.
MinVersion=10.0
OutputDir=..\dist
OutputBaseFilename=APOLO-2.3.0-windows-x86_64-setup
SetupIconFile=apolo.ico
UninstallDisplayIcon={app}\apolo.ico
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
CloseApplications=yes
RestartApplications=no
SetupLogging=yes

[Languages]
Name: "spanish"; MessagesFile: "compiler:Languages\Spanish.isl"

[Tasks]
Name: "desktopicon"; Description: "Crear un acceso directo en el escritorio"; GroupDescription: "Accesos directos:"; Flags: unchecked

[Files]
Source: "..\dist\APOLO-2.3.0-x86_64.exe"; DestDir: "{app}"; DestName: "{#MyAppExeName}"; Flags: ignoreversion
Source: "..\dist\apolo.png"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "apolo.ico"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\dist\windows-deps\FFMPEG-LICENSE.txt"; DestDir: "{app}"; Flags: ignoreversion
; Dependencias de YouTube Music. Van a la carpeta que ya usa APOLO y se
; conserva cualquier copia existente (yt-dlp puede haberse actualizado solo).
Source: "..\dist\windows-deps\yt-dlp.exe"; DestDir: "{localappdata}\music-player\bin"; Flags: onlyifdoesntexist
Source: "..\dist\windows-deps\ffmpeg.exe"; DestDir: "{localappdata}\music-player\bin"; Flags: onlyifdoesntexist
Source: "..\dist\windows-deps\ffprobe.exe"; DestDir: "{localappdata}\music-player\bin"; Flags: onlyifdoesntexist

[Icons]
Name: "{autoprograms}\APOLO"; Filename: "{app}\{#MyAppExeName}"; WorkingDir: "{app}"; IconFilename: "{app}\apolo.ico"; AppUserModelID: "APOLO.MusicPlayer"
Name: "{autodesktop}\APOLO"; Filename: "{app}\{#MyAppExeName}"; WorkingDir: "{app}"; IconFilename: "{app}\apolo.ico"; AppUserModelID: "APOLO.MusicPlayer"; Tasks: desktopicon

[Run]
Filename: "{app}\{#MyAppExeName}"; Description: "Abrir APOLO"; Flags: nowait postinstall skipifsilent

[Code]
procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  LocalDir, RoamingDir: String;
begin
  if (CurUninstallStep = usPostUninstall) and (not UninstallSilent) then
  begin
    LocalDir := ExpandConstant('{localappdata}\music-player');
    RoamingDir := ExpandConstant('{userappdata}\music-player');
    if DirExists(LocalDir) or DirExists(RoamingDir) then
    begin
      if MsgBox('¿Eliminar también los datos de APOLO?' + #13#10 + #13#10 +
                'Incluye ajustes, cola, listas, carátulas y pistas de YouTube.' + #13#10 +
                'Las dependencias que instaló APOLO se eliminan con el programa.' + #13#10 +
                'Si eliges No, tus datos se conservarán para una futura instalación.',
                mbConfirmation, MB_YESNO or MB_DEFBUTTON2) = IDYES then
      begin
        DelTree(LocalDir, True, True, True);
        DelTree(RoamingDir, True, True, True);
      end;
    end;
  end;
end;
