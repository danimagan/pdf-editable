; Instalador de «PDF Editable» para Windows (Inno Setup 6). Lo compila packaging\windows\empaquetar.ps1.
; Se instala para el usuario (%LOCALAPPDATA%\Programs\PDF Editable), sin permisos de administrador.
;
; La app lo usa para actualizarse (crates\app\src\actualizaciones.rs): lo descarga, comprueba la suma y la firma, lo lanza
; con /VERYSILENT /SUPPRESSMSGBOXES /NORESTART /SP- /REABRIR=1 y se cierra. El instalador espera a que termine, instala
; encima y la vuelve a abrir.
; Este archivo va en UTF-8 con BOM, por las tildes.

#ifndef Version
  #error Falta la versión: compílalo con empaquetar.ps1
#endif
#define Nombre "PDF Editable"
#define Exe "pdf-editable-app.exe"
; Los avisa la app mientras está abierta (crates\aislado\src\lib.rs): la ventana principal, y los editores sueltos y la
; terminal.
#define App "pdf-editable-app"
#define EnUso "pdf-editable-en-uso"
; No cambiar nunca: identifica la app para actualizarla y desinstalarla.
#define Id "1B005246-899C-4522-B4C2-66F030A1E777"
#define ClaveDesinstalar "Software\Microsoft\Windows\CurrentVersion\Uninstall\{" + Id + "}_is1"
#define Web "https://github.com/danimagan/pdf-editable"

[Setup]
AppId={{{#Id}}
AppName={#Nombre}
AppVersion={#Version}
AppVerName={#Nombre} {#Version}
AppPublisher=dmgtools
AppPublisherURL={#Web}
AppSupportURL={#Web}/issues
AppUpdatesURL={#Web}/releases
VersionInfoVersion={#Version}
VersionInfoProductName={#Nombre}
VersionInfoDescription=Instalador de {#Nombre}
VersionInfoCopyright=© 2026 dmgtools. Licencia MIT
DefaultDirName={autopf}\{#Nombre}
DisableProgramGroupPage=yes
DisableDirPage=auto
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
; Windows 10 1703: la primera con el aislamiento que usa la app
MinVersion=10.0.15063
OutputDir={#Salida}
OutputBaseFilename=pdf-editable-{#Version}-windows-x64-instalador
SetupIconFile={#Icono}
UninstallDisplayIcon={app}\{#Exe}
UninstallDisplayName={#Nombre}
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern dynamic
; Con la app abierta, el instalador y el desinstalador piden cerrarla
AppMutex={#App},{#EnUso}
CloseApplications=yes
ChangesEnvironment=yes
LicenseFile=..\..\LICENSE
ShowLanguageDialog=no

[Languages]
Name: "es"; MessagesFile: "compiler:Languages\Spanish.isl"

[Tasks]
Name: "escritorio"; Description: "Crear un icono en el escritorio"; Flags: unchecked
Name: "terminal"; Description: "Poder usar la orden «pdf-editable» en cualquier terminal (añade la app al PATH)"; Flags: unchecked

[Files]
Source: "{#Origen}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{autoprograms}\{#Nombre}"; Filename: "{app}\{#Exe}"
Name: "{autodesktop}\{#Nombre}"; Filename: "{app}\{#Exe}"; Tasks: escritorio

[Run]
Filename: "{app}\{#Exe}"; Description: "Abrir {#Nombre}"; Flags: nowait postinstall skipifsilent
Filename: "{app}\{#Exe}"; Flags: nowait; Check: Reabrir

[Code]
const
  Entorno = 'Environment';

var
  VersionAnterior: String;   // La que ya está instalada, o nada
  Terminada: Boolean;

// La app lanza el instalador con /REABRIR=1 y se cierra.
function Reabrir(): Boolean;
begin
  Result := ExpandConstant('{param:REABRIR|0}') = '1';
end;

function Instalado(Dato: String): String;
begin
  if not RegQueryStringValue(HKCU, '{#ClaveDesinstalar}', Dato, Result) then
    Result := '';
end;

// Quita y devuelve el primer número de una versión «X.Y.Z».
function PrimerNumero(var Version: String): Integer;
var
  P: Integer;
begin
  P := Pos('.', Version + '.');
  Result := StrToIntDef(Copy(Version, 1, P - 1), 0);
  Delete(Version, 1, P);
end;

function EsMasNueva(A, B: String): Boolean;
var
  I, X, Y: Integer;
begin
  Result := False;
  for I := 1 to 3 do
  begin
    X := PrimerNumero(A);
    Y := PrimerNumero(B);
    if X <> Y then
    begin
      Result := X > Y;
      Exit;
    end;
  end;
end;

function InitializeSetup(): Boolean;
var
  Espera: Integer;
begin
  Result := True;
  VersionAnterior := Instalado('DisplayVersion');
  if Reabrir() then
  begin
    // Al actualizar desde la app, hasta 60 segundos para que termine de cerrarse
    Espera := 0;
    while CheckForMutexes('{#App},{#EnUso}') and (Espera < 600) do
    begin
      Sleep(100);
      Espera := Espera + 1;
    end;
  end
  else if (VersionAnterior <> '') and EsMasNueva(VersionAnterior, '{#Version}') then
    // En silencio, no
    Result := SuppressibleMsgBox('Ya tienes instalada la versión ' + VersionAnterior + ', más nueva que esta ({#Version}).' + #13#10#13#10 +
                                 '¿Quieres sustituirla por esta versión anterior? Tu configuración se conserva.',
                                 mbConfirmation, MB_YESNO or MB_DEFBUTTON2, IDNO) = IDYES;
end;

// Al instalar encima de otra, la licencia ya se aceptó.
function ShouldSkipPage(PageID: Integer): Boolean;
begin
  Result := (PageID = wpLicense) and (VersionAnterior <> '');
end;

// Windows oculta «Cancelar» en la última página: «Finalizar» va en su sitio, en la esquina.
procedure CurPageChanged(CurPageID: Integer);
begin
  if CurPageID = wpFinished then
    WizardForm.NextButton.Left := WizardForm.CancelButton.Left;
end;

// La carpeta de la app, en el PATH del usuario o fuera de él. Lo demás se deja como está, también las variables (%…%).
procedure CambiarPath(Puesto: Boolean);
var
  Viejo, Nuevo, Resto, Parte, Carpeta: String;
  P: Integer;
  Esta: Boolean;
begin
  Carpeta := ExpandConstant('{app}');
  if not RegQueryStringValue(HKCU, Entorno, 'Path', Viejo) then
  begin
    // Si existe pero no se puede leer, no se toca
    if RegValueExists(HKCU, Entorno, 'Path') or not Puesto then
      Exit;
    Viejo := '';
  end;
  Resto := Viejo;
  Nuevo := '';
  Esta := False;
  while Resto <> '' do
  begin
    P := Pos(';', Resto + ';');
    Parte := Copy(Resto, 1, P - 1);
    Delete(Resto, 1, P);
    if CompareText(RemoveBackslashUnlessRoot(Parte), Carpeta) = 0 then
      Esta := True
    else if Parte <> '' then
      Nuevo := Nuevo + Parte + ';';
  end;
  if Puesto = Esta then
    Exit;
  if Puesto then
    Nuevo := Nuevo + Carpeta
  else
    SetLength(Nuevo, Length(Nuevo) - 1);
  RegWriteExpandStringValue(HKCU, Entorno, 'Path', Nuevo);
end;

procedure CurStepChanged(CurStep: TSetupStep);
begin
  if CurStep = ssPostInstall then
    CambiarPath(WizardIsTaskSelected('terminal'));
  if CurStep = ssDone then
    Terminada := True;
end;

// Si la actualización no ha salido, se vuelve a abrir la app que había.
procedure DeinitializeSetup();
var
  Codigo: Integer;
begin
  if Reabrir() and not Terminada and (Instalado('InstallLocation') <> '') then
    Exec(Instalado('InstallLocation') + '{#Exe}', '', '', SW_SHOWNORMAL, ewNoWait, Codigo);
end;

// La app quita lo que deja fuera de su carpeta (crates\app\src\desinstalar.rs). La configuración se conserva, salvo que
// se diga que no; en silencio, con /BORRARCONFIGURACION=1.
procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  Que: String;
  Borrar, Codigo: Integer;
begin
  if CurUninstallStep <> usUninstall then
    Exit;
  Borrar := IDNO;
  if ExpandConstant('{param:BORRARCONFIGURACION|0}') = '1' then
    Borrar := IDYES
  else if not UninstallSilent() then
    Borrar := MsgBox('¿Quieres borrar también tu configuración de {#Nombre}?' + #13#10#13#10 +
                     'Si la conservas, la tendrás igual si la vuelves a instalar. Tus PDF no se tocan.',
                     mbConfirmation, MB_YESNO or MB_DEFBUTTON2);
  Que := '--desinstalar';
  if Borrar = IDYES then
    Que := Que + ' --con-configuracion';
  Exec(ExpandConstant('{app}\{#Exe}'), Que, '', SW_HIDE, ewWaitUntilTerminated, Codigo);
  CambiarPath(False);
end;
