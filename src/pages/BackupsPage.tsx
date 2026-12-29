// SPDX-License-Identifier: GPL-3.0-or-later
import { useCallback, useEffect, useState } from 'react';
import {
  AlertTriangle,
  CheckCircle2,
  Database,
  DatabaseBackup,
  Download,
  KeyRound,
  Lock,
  Network,
  RefreshCw,
  RotateCcw,
  ShieldCheck,
  Wifi,
} from 'lucide-react';
import { api, downloadExportedDatabase } from '../api';
import { useAuth, useToast } from '../context';
import type {
  BackupInfo,
  CustodyStatus,
  MasterChallengeResponse,
  MasterGrantResponse,
  RestoreInspectResponse,
} from '../types';
import {
  CodeBox,
  ConfirmModal,
  EmptyState,
  Field,
  LoadingBlock,
  Modal,
  Msg,
  PageHead,
  Spinner,
  cx,
} from '../components/ui';
import { RestoreFlow } from '../components/RestoreFlow';
import { fmtBytes, fmtDate, fmtDateTime } from '../utils';

interface BackupsPayload {
  directorio: string;
  directorio_por_defecto: string;
  auto: boolean;
  retencion: number;
  custodia: CustodyStatus;
  respaldos: BackupInfo[];
  lan_url: string | null;
  tls_fingerprint: string | null;
}

interface MasterStatus {
  active: boolean;
  expires_at: string | null;
  bucket_date: string | null;
}

function labelTipo(label: string): string {
  if (label.startsWith('automatico')) return 'Automático';
  if (label.startsWith('manual')) return 'Manual';
  if (label.startsWith('previo_restauracion')) return 'Previo a restauración';
  if (label.startsWith('previo_cierre')) return 'Previo al cierre de ciclo';
  return label;
}

export function BackupsPage() {
  const { session } = useAuth();
  const toast = useToast();
  const [data, setData] = useState<BackupsPayload | null>(null);
  const [master, setMaster] = useState<MasterStatus | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [creating, setCreating] = useState(false);
  const [restoreOpen, setRestoreOpen] = useState(false);
  const [masterOpen, setMasterOpen] = useState(false);
  const [exportOpen, setExportOpen] = useState(false);
  const [exportConfirm, setExportConfirm] = useState(false);
  const [exportUnderstood, setExportUnderstood] = useState(false);
  const [exportBusy, setExportBusy] = useState(false);
  const [enrollCode, setEnrollCode] = useState('');
  const [enrollBusy, setEnrollBusy] = useState(false);
  const [enrollError, setEnrollError] = useState<string | null>(null);
  const [importCode, setImportCode] = useState<string | null>(null);
  const [importInstructions, setImportInstructions] = useState<string[]>([]);

  const load = useCallback(async () => {
    setError(null);
    try {
      const [b, m] = await Promise.all([
        api<BackupsPayload>('/api/backups'),
        api<MasterStatus>('/api/master/status'),
      ]);
      setData(b);
      setMaster(m);
    } catch (e) {
      setError((e as Error).message);
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void load();
  }, [load]);

  const createBackup = async () => {
    setCreating(true);
    try {
      const r = await api<{ backup: BackupInfo; mensaje: string }>('/api/backups', { method: 'POST', body: {} });
      toast.success(`Respaldo creado: ${r.backup.filename}`);
      await load();
    } catch (e) {
      toast.error((e as Error).message);
    } finally {
      setCreating(false);
    }
  };

  const enrollCustody = async () => {
    setEnrollError(null);
    const code = enrollCode.trim();
    if (!code) {
      setEnrollError('Pega el código de inscripción que mostró la app custodia (AMXE1.…).');
      return;
    }
    setEnrollBusy(true);
    try {
      const r = await api<{ import_code: string; instructions: string[] }>('/api/custody', {
        method: 'POST',
        body: { enrollment_code: code },
      });
      setImportCode(r.import_code);
      setImportInstructions(r.instructions);
      setEnrollCode('');
      toast.success('Custodia inscrita. Guarda ahora el código de importación.');
      await load();
    } catch (e) {
      setEnrollError((e as Error).message);
    } finally {
      setEnrollBusy(false);
    }
  };

  const doExport = async () => {
    setExportBusy(true);
    try {
      const fn = await downloadExportedDatabase();
      toast.success(`Base abierta exportada: ${fn}. Guárdala en un medio seguro y elimínala cuando termines.`);
      setExportOpen(false);
      setExportConfirm(false);
      setExportUnderstood(false);
      await load();
    } catch (e) {
      toast.error((e as Error).message);
    } finally {
      setExportBusy(false);
    }
  };

  if (loading) {
    return <div className="page"><div className="card"><LoadingBlock label="Cargando estado de respaldos…" /></div></div>;
  }
  if (error || !data) {
    return (
      <div className="page">
        <div className="card"><EmptyState icon={<DatabaseBackup size={26} />} title="No se pudo cargar Respaldos" text={error ?? 'Intenta de nuevo.'} action={<button type="button" className="btn btn-primary" onClick={() => void load()}>Reintentar</button>} /></div>
      </div>
    );
  }

  return (
    <div className="page">
      <PageHead
        title="Respaldos y seguridad"
        subtitle="Copias cifradas de la base, custodia de la llave maestra y extracción controlada. Los respaldos se guardan sin conexión a internet, en el equipo anfitrión o en un medio local."
        actions={
          <>
            <button type="button" className="btn btn-secondary" onClick={() => void load()}><RefreshCw size={15} /> Actualizar</button>
            <button type="button" className="btn btn-primary" onClick={() => void createBackup()} disabled={creating}>
              {creating ? <Spinner size={15} /> : <DatabaseBackup size={16} />} Crear respaldo ahora
            </button>
          </>
        }
      />

      <div className="grid grid-2 mb-2" style={{ alignItems: 'start' }}>
        <div className="card card-pad">
          <div className="card-head">
            <div>
              <div className="card-title"><KeyRound size={16} style={{ verticalAlign: -3, marginRight: 5 }} />Custodia de la llave maestra</div>
              <div className="card-sub">La llave que recupera la base vive en otro dispositivo, nunca en este equipo.</div>
            </div>
            <span className={cx('badge', data.custodia.configurada ? 'badge-green' : 'badge-amber')}>
              {data.custodia.configurada ? <ShieldCheck size={12} /> : <AlertTriangle size={12} />}
              {data.custodia.configurada ? 'Configurada' : 'Pendiente'}
            </span>
          </div>

          {data.custodia.configurada ? (
            <div className="stack" style={{ gap: 12 }}>
              <div className="callout callout-success">
                <ShieldCheck size={18} />
                <span>La custodia está inscrita. Para restaurar un respaldo o extraer la base se pedirá un reto que solo la app custodia en el otro dispositivo puede responder.</span>
              </div>
              <div className="form-grid">
                <div><div className="tiny muted">Huella de la custodia</div><div className="strong fingerprint">{data.custodia.key_id}</div></div>
                <div><div className="tiny muted">Inscrita</div><div className="strong">{fmtDateTime(data.custodia.enrolled_at)}</div></div>
                <div><div className="tiny muted">ID de bóveda</div><div className="strong fingerprint">{data.custodia.vault_id}</div></div>
              </div>
              <div className="hint">
                Guarda el archivo de la app custodia y su contraseña maestra en un lugar seguro y separado. Si se pierden, no será posible restaurar respaldos en un equipo nuevo ni extraer la base con llave maestra.
              </div>
            </div>
          ) : (
            <>
              <div className="callout callout-warn mb-2">
                <AlertTriangle size={18} />
                <div>
                  <strong>La custodia aún no está configurada.</strong> Sin ella no se pueden restaurar respaldos en un equipo nuevo ni extraer la base con llave maestra. Configúrala cuanto antes.
                </div>
              </div>
              <label className="field-label" htmlFor="custody-code">Código de inscripción de la app custodia</label>
              <textarea
                id="custody-code"
                className="textarea code-box mt-1"
                style={{ fontSize: 12.5, minHeight: 66 }}
                placeholder="AMXE1.…"
                value={enrollCode}
                onChange={(e) => setEnrollCode(e.target.value.trim())}
                spellCheck={false}
                autoCapitalize="off"
              />
              {enrollError && <div className="mt-1"><Msg kind="error">{enrollError}</Msg></div>}
              <div className="row row-wrap mt-2">
                <button type="button" className="btn btn-primary" onClick={() => void enrollCustody()} disabled={enrollBusy}>
                  {enrollBusy ? <Spinner size={15} /> : <ShieldCheck size={16} />} Inscribir custodia
                </button>
              </div>
              <div className="hint mt-2">
                En el dispositivo de custodia ejecuta <code>aulamx-custodian init</code>. Copia aquí el código <code>AMXE1.…</code> que muestra. Después deberás importar en la custodia el código que AulaMX genere al inscribir.
              </div>
              {importCode && (
                <div className="card card-pad mt-2" style={{ background: 'var(--surface-2)' }}>
                  <div className="field-label mb-2"><CheckCircle2 size={14} style={{ verticalAlign: -2 }} /> Código de importación para la app custodia</div>
                  <CodeBox text={importCode} label="Código de importación" />
                  <ol className="hint" style={{ paddingLeft: 18, marginTop: 8 }}>
                    {(importInstructions.length ? importInstructions : [
                      'En el dispositivo de custodia ejecuta: aulamx-custodian import.',
                      'Pega el código cuando lo solicite.',
                      'Conserva el archivo de custodia en un lugar seguro y separado de este equipo.',
                    ]).map((s, i) => <li key={i} style={{ marginBottom: 3 }}>{s}</li>)}
                  </ol>
                </div>
              )}
            </>
          )}
        </div>

        <div className="card card-pad">
          <div className="card-head">
            <div>
              <div className="card-title"><Network size={16} style={{ verticalAlign: -3, marginRight: 5 }} />Acceso en la red local y certificado</div>
              <div className="card-sub">Clientes en la misma red pueden usar AulaMX desde su navegador mediante HTTPS local.</div>
            </div>
            <span className="badge badge-teal"><Wifi size={12} /> Sin internet</span>
          </div>
          {data.lan_url ? (
            <div className="stack" style={{ gap: 12 }}>
              <div>
                <div className="tiny muted">Dirección para docentes y secretaría en la red local</div>
                <div className="copy-row" style={{ marginTop: 4 }}>
                  <div className="code-box" style={{ flex: 1 }}>{data.lan_url}</div>
                  <button type="button" className="btn btn-secondary btn-sm" onClick={() => void navigator.clipboard?.writeText(data.lan_url!).catch(() => undefined)}>Copiar</button>
                </div>
              </div>
              <div>
                <div className="tiny muted">Huella SHA-256 del certificado del servidor</div>
                <div className="fingerprint" style={{ marginTop: 3 }}>{data.tls_fingerprint}</div>
              </div>
              <div className="row row-wrap">
                <a className="btn btn-secondary" href="/api/tls/ca.pem" download="aulamx-ca.pem"><Download size={16} /> Descargar certificado CA</a>
              </div>
              <div className="hint">
                Para evitar avisos del navegador, instala el certificado <code>aulamx-ca.pem</code> como autoridad de confianza en cada dispositivo cliente y abre la dirección LAN. La base se desbloquea automáticamente cuando un docente, subdirector(a) o director(a) inicia sesión, ya sea en el anfitrión o desde la red local; los clientes remotos usan HTTPS.
              </div>
              <div className="callout callout-info">
                <Lock size={18} />
                <span>El tráfico de la red local viaja cifrado con TLS. Aun así, se recomienda usar una red Wi-Fi de la escuela con contraseña y no compartir la red con invitados.</span>
              </div>
            </div>
          ) : (
            <div className="callout callout-warn">
              <AlertTriangle size={18} />
              <span>No se detectó una dirección IPv4 de red local o el puerto LAN está ocupado. Verifica la conexión del equipo anfitrión y reinicia el servicio (`aulamx.service`) o la aplicación. El acceso local en este equipo sigue disponible.</span>
            </div>
          )}
        </div>
      </div>

      <div className="card card-pad mb-2">
        <div className="card-head">
          <div>
            <div className="card-title"><DatabaseBackup size={16} style={{ verticalAlign: -3, marginRight: 5 }} />Respaldos cifrados</div>
            <div className="card-sub">
              Carpeta: <code>{data.directorio}</code> · Respaldo automático: {data.auto ? 'activado' : 'desactivado'} · Retención: {data.retencion} copias automáticas
            </div>
          </div>
          <button type="button" className="btn btn-soft btn-sm" onClick={() => void createBackup()} disabled={creating}>
            {creating ? <Spinner size={14} /> : <DatabaseBackup size={14} />} Crear respaldo
          </button>
        </div>
        {data.respaldos.length === 0 ? (
          <EmptyState icon={<Database size={26} />} title="Aún no hay respaldos" text="Crea el primer respaldo manual. Si activas el respaldo automático en Configuración, AulaMX hará una copia diaria mientras esté abierto." />
        ) : (
          <div className="table-wrap">
            <table className="table compact" style={{ minWidth: 820 }}>
              <thead>
                <tr><th>Archivo</th><th>Fecha de creación</th><th>Tipo</th><th>Contenido</th><th className="num">Tamaño</th><th>SHA-256</th><th className="right">Acciones</th></tr>
              </thead>
              <tbody>
                {data.respaldos.map((b) => (
                  <tr key={b.filename}>
                    <td><strong style={{ fontFamily: 'ui-monospace, monospace', fontSize: 12 }}>{b.filename}</strong></td>
                    <td style={{ whiteSpace: 'nowrap' }}>{fmtDateTime(b.created_at)}</td>
                    <td>
                      <span className={cx('badge', b.label.startsWith('automatico') ? 'badge-blue' : b.label.startsWith('previo') ? 'badge-amber' : 'badge-green')}>{labelTipo(b.label)}</span>
                    </td>
                    <td className="small">{b.school}<div className="tiny muted">Ciclo {b.ciclo_escolar}</div></td>
                    <td className="num">{fmtBytes(b.size_bytes)}</td>
                    <td><span className="fingerprint" title={b.sha256}>{b.sha256.slice(0, 12)}…</span></td>
                    <td className="right">
                      <button type="button" className="btn btn-soft btn-sm" onClick={() => setRestoreOpen(true)}><RotateCcw size={14} /> Restaurar</button>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}
        <div className="hint mt-2">
          Los archivos <code>.aulamx</code> están cifrados con una clave aleatoria envuelta por la llave de la base; incluyen el vault necesario para recuperar la instalación. Copia los respaldos a una USB o NAS local y guárdalos separados del equipo anfitrión. Para cambiar la carpeta, la frecuencia o la retención ve a <strong>Configuración</strong>.
        </div>
      </div>

      <div className="card card-pad">
        <div className="card-head">
          <div>
            <div className="card-title"><KeyRound size={16} style={{ verticalAlign: -3, marginRight: 5 }} />Llave maestra de 24 horas y extracción de la base</div>
            <div className="card-sub">La extracción de la base en texto claro es una operación excepcional para auditoría o migración.</div>
          </div>
          {master?.active ? <span className="badge badge-green"><ShieldCheck size={12} /> Llave vigente</span> : <span className="badge badge-amber"><Lock size={12} /> Sin llave vigente</span>}
        </div>
        <div className="grid grid-2" style={{ alignItems: 'start' }}>
          <div className="stack" style={{ gap: 10 }}>
            {master?.active ? (
              <div className="callout callout-success">
                <ShieldCheck size={18} />
                <div>
                  <strong>Llave maestra validada.</strong> Vigente hasta el {fmtDateTime(master.expires_at)} (día de generación: {master.bucket_date}).
                  Puedes exportar la base abierta desde este equipo. Al vencer, solicita un reto nuevo.
                </div>
              </div>
            ) : (
              <div className="callout callout-warn">
                <Lock size={18} />
                <div>
                  No hay una llave maestra vigente. Para exportar la base abierta o restaurar respaldos con custodia, genera un reto y respóndelo con la app custodia en el otro dispositivo.
                </div>
              </div>
            )}
            <div className="row row-wrap">
              <button type="button" className="btn btn-primary" onClick={() => setMasterOpen(true)} disabled={!data.custodia.configurada}>
                <KeyRound size={16} /> {master?.active ? 'Generar nueva llave maestra' : 'Obtener llave maestra'}
              </button>
              <button type="button" className="btn btn-danger" onClick={() => { setExportUnderstood(false); setExportOpen(true); }} disabled={!master?.active}>
                <Download size={16} /> Exportar base abierta (SQLite)
              </button>
            </div>
            {!data.custodia.configurada && <div className="hint">Primero inscribe la custodia para poder generar la llave maestra.</div>}
            {!session!.es_anfitrion && <div className="hint">La exportación abierta solo está disponible desde el equipo anfitrión.</div>}
          </div>
          <div className="callout callout-danger">
            <AlertTriangle size={18} />
            <div>
              <strong>Advertencia de privacidad.</strong> La base abierta es un archivo SQLite <strong>sin cifrar</strong> con todos los datos del
              alumnado. Solo debe extraerse con autorización formal, en el equipo anfitrión y con la llave maestra vigente. Guárdala en un medio
              seguro, no la envíes por mensajería ni la dejes en carpetas compartidas, y elimínala al terminar. La operación queda registrada en la bitácora.
            </div>
          </div>
        </div>
      </div>

      <Modal
        open={restoreOpen}
        onClose={() => setRestoreOpen(false)}
        title="Restaurar un respaldo"
        subtitle="Reemplaza la base actual por una copia cifrada validada"
        size="md"
        dismissible={false}
      >
        {restoreOpen && (
          <RestoreFlow
            mode="online"
            onClose={() => setRestoreOpen(false)}
            onApplied={() => {
              setRestoreOpen(false);
              window.location.reload();
            }}
          />
        )}
      </Modal>

      <MasterKeyModal
        open={masterOpen}
        onClose={() => setMasterOpen(false)}
        onGranted={() => {
          setMasterOpen(false);
          void load();
        }}
      />

      <ConfirmModal
        open={exportOpen}
        title="Exportar base abierta sin cifrar"
        confirmLabel="Exportar base abierta"
        danger
        busy={exportBusy}
        onClose={() => { if (!exportBusy) setExportOpen(false); }}
        onConfirm={() => { if (exportUnderstood) void doExport(); else toast.error('Marca la casilla para confirmar que entiendes el riesgo.'); }}
      >
        <p>Se generará un archivo <strong>SQLite en texto claro</strong> con toda la información del plantel y se descargará en este equipo. La operación requiere que tu llave maestra siga vigente y quedará auditada.</p>
        <div className="callout callout-danger">
          <AlertTriangle size={18} />
          <span>No cifra ni protege contraseñas de acceso (solo contiene sus hashes) y expone nombres, CURP, tutores, calificaciones, asistencia y PCA; por seguridad omite las plantillas biométricas. Manipúlalo como documento confidencial.</span>
        </div>
        <label className="checkbox-row">
          <input type="checkbox" checked={exportUnderstood} onChange={(e) => setExportUnderstood(e.target.checked)} />
          <span>Entiendo que el archivo no estará cifrado y me hago responsable de su resguardo y eliminación.</span>
        </label>
      </ConfirmModal>
    </div>
  );
}

function MasterKeyModal({ open, onClose, onGranted }: { open: boolean; onClose: () => void; onGranted: () => void }) {
  const [challenge, setChallenge] = useState<MasterChallengeResponse | null>(null);
  const [respuesta, setRespuesta] = useState('');
  const [busy, setBusy] = useState(false);
  const [validating, setValidating] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [grant, setGrant] = useState<MasterGrantResponse | null>(null);

  const ask = async () => {
    setBusy(true);
    setError(null);
    setGrant(null);
    setRespuesta('');
    try {
      setChallenge(await api<MasterChallengeResponse>('/api/master/challenge', { method: 'POST', body: {} }));
    } catch (e) {
      setError((e as Error).message);
    } finally {
      setBusy(false);
    }
  };

  useEffect(() => {
    if (open) void ask();
    else {
      setChallenge(null);
      setRespuesta('');
      setError(null);
      setGrant(null);
    }
  }, [open]);

  const validate = async () => {
    if (!challenge || !respuesta.trim()) return;
    setValidating(true);
    setError(null);
    try {
      const g = await api<MasterGrantResponse>('/api/master/respond', {
        method: 'POST',
        body: { pending_id: challenge.pending_id, response_code: respuesta.trim() },
      });
      setGrant(g);
    } catch (e) {
      setError((e as Error).message);
    } finally {
      setValidating(false);
    }
  };

  return (
    <Modal
      open={open}
      onClose={() => { if (!validating && !busy) onClose(); }}
      title="Obtener llave maestra de 24 horas"
      subtitle="Un reto de un solo uso, respondido por la app custodia en el otro dispositivo"
      size="md"
      dismissible={false}
      footer={
        grant ? (
          <button type="button" className="btn btn-primary" onClick={onGranted}>Continuar</button>
        ) : (
          <>
            <button type="button" className="btn btn-secondary" onClick={onClose} disabled={validating || busy}>Cancelar</button>
            <button type="button" className="btn btn-primary" onClick={() => void validate()} disabled={!challenge || !respuesta.trim() || validating || busy}>
              {validating ? <Spinner size={15} /> : <ShieldCheck size={16} />} Validar y obtener llave
            </button>
          </>
        )
      }
    >
      <div className="stack" style={{ gap: 14 }}>
        {error && <Msg kind="error">{error}</Msg>}
        {grant ? (
          <>
            <div className="callout callout-success">
              <CheckCircle2 size={18} />
              <div>
                <strong>{grant.mensaje}</strong>
                <div className="small mt-1">Vigente hasta: {fmtDateTime(grant.expires_at)} · Día de generación (UTC): {grant.bucket_date}</div>
              </div>
            </div>
            <div className="hint">La autorización queda ligada a esta sesión concreta del director. Si cierras sesión, cambias la contraseña o se reinicia el servidor, deberás generar una llave nueva.</div>
          </>
        ) : (
          <>
            <div className="callout callout-info">
              <KeyRound size={18} />
              <div>
                <strong>1.</strong> Copia el reto AMXQ2 y pégalo en la app custodia: <code>aulamx-custodian respond</code> (o elige «Responder reto» en el menú).
                <br /><strong>2.</strong> La custodia verifica que el reto esté autenticado y devuelve una respuesta que empieza con <code>AMXR2.</code>. Pégala aquí abajo.
              </div>
            </div>
            {busy || !challenge ? (
              <div className="loading-block"><Spinner /> Generando reto…</div>
            ) : (
              <>
                <div>
                  <div className="field-label mb-2">Reto (vence {fmtDateTime(challenge.expires_at)})</div>
                  <CodeBox text={challenge.challenge_code} label="Reto" />
                  <div className="hint mt-1">Huella de custodia que debe responder: <code>{challenge.custodian_key_id}</code></div>
                </div>
                <div>
                  <div className="field-label mb-2">Respuesta de la app custodia</div>
                  <textarea
                    className="textarea code-box"
                    style={{ minHeight: 78, fontSize: 12.5 }}
                    placeholder="AMXR2.…"
                    value={respuesta}
                    onChange={(e) => setRespuesta(e.target.value)}
                    spellCheck={false}
                    autoCapitalize="off"
                    autoCorrect="off"
                  />
                </div>
                <button type="button" className="btn btn-ghost btn-sm" onClick={() => void ask()} disabled={busy || validating}>
                  <RefreshCw size={14} /> Generar otro reto
                </button>
              </>
            )}
          </>
        )}
      </div>
    </Modal>
  );
}
