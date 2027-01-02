import { useRef, useState } from "react";
import type { ReactNode } from "react";
import { ChevronRight, Cpu, FileSpreadsheet, Gamepad2, ListTree } from "lucide-react";
import { api, errText } from "../lib/api";
import { call, toast, useHardware, usePoll } from "../lib/store";
import { PRIORITIES, fmtMb, fmtUnit, maskCount, maskToHex, parseMask } from "../lib/format";
import { groupProcesses, keepOrder, sortGroups } from "../lib/processGroups";
import { saveExcel } from "../lib/excel";
import type { ProcessSort } from "../lib/processGroups";
import type { PriorityClass, ProcessInfo } from "../lib/types";
import { Badge, Btn, Card, Empty, Input, Modal, PageHeader, Select, cx } from "../components/ui";
import { t, tb } from "../lib/i18n";

/** What a row's controls act on: a whole program or one of its processes. */
interface Target {
  name: string;
  exe: string | null;
  procs: ProcessInfo[];
  priority: PriorityClass | "mixed" | null;
  affinity: string | "mixed" | null;
}

/** Applies a change to every process it is allowed on; true when at least one took it. */
async function applyAll(procs: ProcessInfo[], change: (pid: number) => Promise<void>, done: string): Promise<boolean> {
  const results = await Promise.allSettled(procs.map((p) => change(p.pid)));
  const failed = results.filter((r) => r.status === "rejected");
  if (failed.length === procs.length) {
    toast(errText(failed[0]?.reason), "error");
    return false;
  }
  toast(failed.length ? `${done} ${t("{n} işlem değişikliği kabul etmedi.", { n: failed.length })}` : done, "ok");
  return true;
}

function CoresModal({ target, onClose, onDone }: { target: Target; onClose: () => void; onDone: () => void }) {
  const hw = useHardware();
  const n = hw?.cpu.logicalCores ?? Math.max(1, navigator.hardwareConcurrency || 8);
  const full = (1n << BigInt(n)) - 1n;
  const [mask, setMask] = useState<bigint>(() => (target.affinity === "mixed" ? full : parseMask(target.affinity) || full));
  const toggle = (i: number) => setMask((m) => m ^ (1n << BigInt(i)));
  const groups = hw?.cpu.groups ?? [];

  return (
    <Modal title={t("Çekirdekler: {name}", { name: target.name })} onClose={onClose}>
      <p className="mb-4 text-[13px] leading-relaxed text-dim">{t("Program yalnızca seçili çekirdeklerde çalışır. Ayar, program kapanana kadar geçerlidir.")}</p>
      <div className="mb-3 flex flex-wrap gap-1.5">
        <Btn small onClick={() => setMask(full)}>
          {t("Tümü")}
        </Btn>
        {groups
          .filter((g) => g.kind !== "all")
          .map((g) => (
            <Btn small key={g.id} onClick={() => setMask(parseMask(g.mask))}>
              {tb(g.label)}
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
              aria-pressed={!!on}
              onClick={() => toggle(i)}
              className={`num h-8 cursor-pointer rounded-lg border text-xs ${on ? "border-accent/60 bg-accent/15 text-accent" : "border-line2 bg-panel2 text-faint"}`}
            >
              {i}
            </button>
          );
        })}
      </div>
      <div className="mt-4 flex items-center gap-2">
        <span className="num text-xs text-dim">{t("{n} çekirdek", { n: maskCount(maskToHex(mask)) })}</span>
        <Btn className="ml-auto" onClick={onClose}>
          {t("Vazgeç")}
        </Btn>
        <Btn
          variant="primary"
          disabled={mask === 0n}
          onClick={async () => {
            const reachable = target.procs.filter((p) => p.affinity);
            if (await applyAll(reachable, (pid) => api.setProcessAffinity(pid, maskToHex(mask)), t("{name}: çekirdekler ayarlandı.", { name: target.name }))) {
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

function ProcessRow({ target, cpu, memMb, sub, first, onCores, onDone }: { target: Target; cpu: number; memMb: number; sub?: boolean; first: ReactNode; onCores: () => void; onDone: () => void }) {
  const setPriority = (v: PriorityClass | "mixed") => {
    if (v === "mixed") return;
    if (v === "realtime" && !window.confirm(t("Gerçek zamanlı öncelik sistemi kilitleyebilir. Devam edilsin mi?"))) return;
    const reachable = target.procs.filter((p) => p.priority);
    void applyAll(reachable, (pid) => api.setProcessPriority(pid, v), t("{name}: öncelik güncellendi.", { name: target.name })).then(onDone);
  };
  return (
    <tr className={cx("border-b border-line/50 hover:bg-panel2/40", sub && "bg-bg/40 text-dim")} title={target.exe ?? undefined}>
      <td className="w-full max-w-0 py-1.5 pl-2 pr-4">{first}</td>
      <td className="num px-2 text-right" style={{ color: cpu > 25 ? "var(--color-warn)" : undefined }}>
        {fmtUnit(cpu, 1, "%")}
      </td>
      <td className="num whitespace-nowrap px-2 text-right text-dim">{fmtMb(memMb)}</td>
      <td className="px-2 pl-4">
        {target.priority ? (
          <Select<PriorityClass | "mixed"> className="h-7 w-32" value={target.priority} onChange={setPriority} options={target.priority === "mixed" ? [{ value: "mixed", label: t("Karışık") }, ...PRIORITIES] : PRIORITIES} />
        ) : (
          <Badge>{t("Erişim yok")}</Badge>
        )}
      </td>
      <td className="whitespace-nowrap px-2">
        {target.affinity ? (
          <Btn small className="w-28" onClick={onCores}>
            <Cpu />
            <span className="num">{target.affinity === "mixed" ? t("Karışık") : t("{n} çekirdek", { n: maskCount(target.affinity) })}</span>
          </Btn>
        ) : (
          <span className="text-faint">—</span>
        )}
      </td>
      <td className="pr-4 text-right">
        {target.exe && !sub && (
          <Btn
            small
            variant="ghost"
            aria-label={t("{name} programını oyun listesine ekle", { name: target.name })}
            title={t("Oyun listesine ekle: çalıştığında oyun modu, oyun fan profili ve kısılma uyarısı devreye girer")}
            onClick={() => void call(api.addManualGame(target.exe!, null)).then((g) => g && toast(t("{name} oyunlara eklendi", { name: g.name }), "ok"))}
          >
            <Gamepad2 />
          </Btn>
        )}
      </td>
    </tr>
  );
}

export default function Processes() {
  const { data, error, refresh } = usePoll<ProcessInfo[]>(() => api.listProcesses(), 3000);
  const [q, setQ] = useState("");
  const [sort, setSort] = useState<ProcessSort>("cpu");
  const [open, setOpen] = useState<ReadonlySet<string>>(new Set());
  const [edit, setEdit] = useState<Target | null>(null);

  // While the mouse is over the list its rows keep their places, or a click would hit the wrong one.
  const [over, setOver] = useState(false);
  const order = useRef<string[]>([]);

  const groups = groupProcesses(data ?? []);
  const sorted = sortGroups(groups, sort, q);
  const rows = over ? keepOrder(sorted, order.current) : sorted;
  order.current = rows.map((g) => g.key);
  const toggle = (key: string) =>
    setOpen((cur) => {
      const next = new Set(cur);
      if (!next.delete(key)) next.add(key);
      return next;
    });
  const done = () => void refresh();

  return (
    <div className="flex h-full min-h-0 flex-col">
      <PageHeader
        title={t("İşlemler")}
        sub={t("Programların kullandığı işlemci ve bellek. Öncelik ve çekirdek ayarı, program kapanana kadar geçerlidir.")}
        right={
          <Btn disabled={!data?.length} onClick={() => void saveExcel(t("islemler"), api.exportProcesses)} title={t("Şu an çalışan programları ve işlemleri bir Excel dosyasına yazar")}>
            <FileSpreadsheet /> {t("Excel'e aktar")}
          </Btn>
        }
      />
      <Card
        title={t("{n} program çalışıyor", { n: groups.length })}
        icon={<ListTree />}
        className="min-h-0 flex-1"
        bodyClass="overflow-auto p-0"
        right={
          <>
            <Input placeholder={t("Ad veya PID ara…")} value={q} onChange={(e) => setQ(e.target.value)} className="h-7 w-48" />
            <Select<ProcessSort>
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
          <table className="w-full text-[13px]" onMouseEnter={() => setOver(true)} onMouseLeave={() => setOver(false)}>
            <thead className="sticky top-0 z-10 bg-panel text-xs font-medium text-dim">
              <tr className="border-b border-line">
                <th className="py-2 pl-9 pr-4 text-left font-medium">{t("Program")}</th>
                <th className="px-2 text-right font-medium">CPU</th>
                <th className="px-2 text-right font-medium">{t("Bellek")}</th>
                <th className="px-2 pl-4 text-left font-medium">{t("Öncelik")}</th>
                <th className="px-2 text-left font-medium">{t("Çekirdekler")}</th>
                <th className="pr-4 text-right font-medium">{t("Oyun")}</th>
              </tr>
            </thead>
            {rows.map((g) => {
              const many = g.procs.length > 1;
              const shown = many && open.has(g.key);
              return (
                <tbody key={g.key}>
                  <ProcessRow
                    target={g}
                    cpu={g.cpu}
                    memMb={g.memMb}
                    onCores={() => setEdit(g)}
                    onDone={done}
                    first={
                      many ? (
                        <button type="button" aria-expanded={shown} onClick={() => toggle(g.key)} className="flex h-7 w-full cursor-pointer items-center gap-2 rounded-md pl-1 text-left">
                          <ChevronRight className={cx("size-4 shrink-0 text-faint transition-transform duration-150", shown && "rotate-90")} />
                          <span className="truncate">{g.name}</span>
                          <span className="num shrink-0 text-xs text-faint">{t("{n} işlem", { n: g.procs.length })}</span>
                        </button>
                      ) : (
                        <span className="flex h-7 items-center pl-7">
                          <span className="truncate">{g.name}</span>
                        </span>
                      )
                    }
                  />
                  {shown &&
                    g.procs.map((p) => {
                      const one: Target = { name: `${p.name} (PID ${p.pid})`, exe: p.exe, procs: [p], priority: p.priority, affinity: p.affinity };
                      return <ProcessRow key={p.pid} sub target={one} cpu={p.cpu} memMb={p.memMb} onCores={() => setEdit(one)} onDone={done} first={<span className="num flex h-7 items-center pl-7 text-xs">PID {p.pid}</span>} />;
                    })}
                </tbody>
              );
            })}
          </table>
        ) : (
          <Empty>{error ? tb(error) : data ? t("Aramayla eşleşen program yok.") : t("Okunuyor…")}</Empty>
        )}
      </Card>
      {edit && <CoresModal target={edit} onClose={() => setEdit(null)} onDone={done} />}
    </div>
  );
}
