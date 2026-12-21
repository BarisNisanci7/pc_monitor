import { useMemo, useState } from "react";
import { Cpu, Gamepad2, ListTree, RefreshCw } from "lucide-react";
import { api } from "../lib/api";
import { call, toast, useHardware, usePoll } from "../lib/store";
import { PRIORITIES, fmtMb, maskCount, maskToHex, parseMask } from "../lib/format";
import type { PriorityClass, ProcessInfo } from "../lib/types";
import { Badge, Btn, Card, Empty, Input, Modal, PageHeader, Select, Toggle } from "../components/ui";
import { t, tb } from "../lib/i18n";

type SortKey = "cpu" | "mem" | "name";

function AffinityModal({ proc, onClose, onDone }: { proc: ProcessInfo; onClose: () => void; onDone: () => void }) {
  const hw = useHardware();
  const n = hw?.cpu.logicalCores ?? Math.max(1, navigator.hardwareConcurrency || 8);
  const full = (1n << BigInt(n)) - 1n;
  const [mask, setMask] = useState<bigint>(() => parseMask(proc.affinity) || full);
  const toggle = (i: number) => setMask((m) => m ^ (1n << BigInt(i)));
  const groups = hw?.cpu.groups ?? [];

  return (
    <Modal title={t("CPU benzeşimi — {name} (PID {pid})", { name: proc.name, pid: proc.pid })} onClose={onClose}>
      <div className="mb-3 flex flex-wrap gap-1.5">
        <Btn small onClick={() => setMask(full)}>
          {t("Tümü")}
        </Btn>
        {groups
          .filter((g) => g.kind !== "all")
          .map((g) => (
            <Btn small key={g.id} onClick={() => setMask(parseMask(g.mask))}>
              {g.label}
            </Btn>
          ))}
      </div>
      <div className="grid grid-cols-8 gap-1.5">
        {Array.from({ length: n }, (_, i) => {
          const on = (mask >> BigInt(i)) & 1n;
          return (
            <button
              key={i}
              type="button"
              onClick={() => toggle(i)}
              className={`num h-8 cursor-pointer rounded-lg border text-xs ${on ? "border-accent/60 bg-accent/15 text-accent" : "border-line2 bg-panel2 text-faint"}`}
            >
              {i}
            </button>
          );
        })}
      </div>
      <div className="mt-3 flex items-center gap-2">
        <span className="num text-xs text-dim">
          {maskToHex(mask)} · {t("{n} çekirdek", { n: maskCount(maskToHex(mask)) })}
        </span>
        <Btn className="ml-auto" onClick={onClose}>
          {t("Vazgeç")}
        </Btn>
        <Btn
          variant="primary"
          disabled={mask === 0n}
          onClick={async () => {
            const ok = await call(api.setProcessAffinity(proc.pid, maskToHex(mask)).then(() => true), t("Benzeşim uygulandı"));
            if (ok) {
              onDone();
              onClose();
            }
          }}
        >
          {t("Uygula")}
        </Btn>
      </div>
    </Modal>
  );
}

export default function Processes() {
  const [auto, setAuto] = useState(true);
  const { data, error, refresh } = usePoll<ProcessInfo[]>(() => api.listProcesses(), auto ? 3000 : null);
  const [q, setQ] = useState("");
  const [sort, setSort] = useState<SortKey>("cpu");
  const [edit, setEdit] = useState<ProcessInfo | null>(null);

  const rows = useMemo(() => {
    const ql = q.trim().toLowerCase();
    const list = (data ?? []).filter((p) => !ql || p.name.toLowerCase().includes(ql) || String(p.pid).includes(ql));
    list.sort((a, b) => (sort === "cpu" ? b.cpu - a.cpu : sort === "mem" ? b.memMb - a.memMb : a.name.localeCompare(b.name)));
    return list.slice(0, 400);
  }, [data, q, sort]);

  return (
    <div className="flex h-full min-h-0 flex-col">
      <PageHeader
        title={t("İşlemler")}
        sub={t("Öncelik sınıfı ve CPU benzeşimi yönetimi")}
        right={
          <>
            <Toggle checked={auto} onChange={setAuto} label={t("Otomatik yenile")} />
            <Btn onClick={() => void refresh()}>
              <RefreshCw /> {t("Yenile")}
            </Btn>
          </>
        }
      />
      <Card
        title={t("İşlemler ({n})", { n: `${rows.length}${data && data.length > rows.length ? ` / ${data.length}` : ""}` })}
        icon={<ListTree />}
        className="min-h-0 flex-1"
        bodyClass="overflow-auto p-0"
        right={
          <>
            <Input placeholder={t("Ad veya PID ara…")} value={q} onChange={(e) => setQ(e.target.value)} className="h-7 w-48" />
            <Select<SortKey>
              className="h-7"
              value={sort}
              onChange={setSort}
              options={[
                { value: "cpu", label: t("CPU'ya göre") },
                { value: "mem", label: t("Belleğe göre") },
                { value: "name", label: t("Ada göre") },
              ]}
            />
          </>
        }
      >
        {rows.length ? (
          <table className="w-full text-[13px]">
            <thead className="sticky top-0 z-10 bg-panel text-xs font-medium text-dim">
              <tr className="border-b border-line">
                <th className="px-4 py-2 text-left font-medium">{t("İşlem")}</th>
                <th className="px-2 text-right font-medium">PID</th>
                <th className="px-2 text-right font-medium">CPU</th>
                <th className="px-2 text-right font-medium">{t("Bellek")}</th>
                <th className="px-2 text-left font-medium">{t("Öncelik")}</th>
                <th className="px-4 text-left font-medium">{t("Benzeşim")}</th>
                <th className="pr-4 text-right font-medium">{t("Oyun")}</th>
              </tr>
            </thead>
            <tbody>
              {rows.map((p) => (
                <tr key={p.pid} className="border-b border-line/50 hover:bg-panel2/40" title={p.exe ?? undefined}>
                  <td className="max-w-0 w-full truncate px-4 py-2">{p.name}</td>
                  <td className="num px-2 text-right text-faint">{p.pid}</td>
                  <td className="num px-2 text-right" style={{ color: p.cpu > 25 ? "var(--color-warn)" : undefined }}>
                    {p.cpu.toFixed(1)}%
                  </td>
                  <td className="num whitespace-nowrap px-2 text-right text-dim">{fmtMb(p.memMb)}</td>
                  <td className="px-2">
                    {p.priority ? (
                      <Select<PriorityClass>
                        className="h-7 w-32"
                        value={p.priority}
                        onChange={(v) => {
                          if (v === "realtime" && !window.confirm(t("Gerçek zamanlı öncelik sistemi kilitleyebilir. Devam edilsin mi?"))) return;
                          void call(api.setProcessPriority(p.pid, v), t("{name}: öncelik güncellendi", { name: p.name })).then(refresh);
                        }}
                        options={PRIORITIES}
                      />
                    ) : (
                      <Badge>{t("Erişim yok")}</Badge>
                    )}
                  </td>
                  <td className="whitespace-nowrap px-4">
                    {p.affinity ? (
                      <Btn small onClick={() => setEdit(p)}>
                        <Cpu />
                        <span className="num">{t("{n} çekirdek", { n: maskCount(p.affinity) })}</span>
                      </Btn>
                    ) : (
                      <span className="text-faint">—</span>
                    )}
                  </td>
                  <td className="pr-4 text-right">
                    {p.exe && (
                      <Btn
                        small
                        variant="ghost"
                        title={t("Oyun listesine ekle: çalıştığında oyun modu, oyun fan profili ve kısılma uyarısı devreye girer")}
                        onClick={() =>
                          void call(api.addManualGame(p.exe!, null)).then((g) => g && toast(t("{name} oyunlara eklendi", { name: g.name }), "ok"))
                        }
                      >
                        <Gamepad2 />
                      </Btn>
                    )}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        ) : (
          <Empty>{error ? tb(error) : t("İşlem listesi boş")}</Empty>
        )}
      </Card>
      {edit && <AffinityModal proc={edit} onClose={() => setEdit(null)} onDone={() => void refresh()} />}
    </div>
  );
}
