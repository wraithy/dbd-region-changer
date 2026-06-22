import { useEffect, useMemo, useState } from "react";
import { ArrowDown, ArrowUp, ArrowUpDown, RefreshCw, Undo2, Activity, ShieldAlert, CheckCircle2, Heart, Coffee, Info } from "lucide-react";
import { api } from "./api";
import type { AppliedState, Region } from "./types";
import { Button } from "@/components/ui/button";
import { ScrollArea } from "@/components/ui/scroll-area";
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { cn } from "@/lib/utils";
import { APP_VERSION } from "./version";

type PingState = "idle" | "pinging" | { ms: number } | "failed";
type SortKey = "pretty_name" | "region_code" | "ping";
type SortDir = "asc" | "desc";

export default function App() {
  const [regions, setRegions] = useState<Region[]>([]);
  const [applied, setApplied] = useState<AppliedState | null>(null);
  const [elevated, setElevated] = useState<boolean | null>(null);
  const [loading, setLoading] = useState(true);
  const [busyRegion, setBusyRegion] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [pings, setPings] = useState<Record<string, PingState>>({});
  const [sortKey, setSortKey] = useState<SortKey>("pretty_name");
  const [sortDir, setSortDir] = useState<SortDir>("asc");

  useEffect(() => { void refresh(); }, []);

  useEffect(() => {
    if (!error) return;
    const t = setTimeout(() => setError(null), 5000);
    return () => clearTimeout(t);
  }, [error]);

  useEffect(() => {
    if (!notice) return;
    const t = setTimeout(() => setNotice(null), 5000);
    return () => clearTimeout(t);
  }, [notice]);

  async function refresh() {
    setLoading(true);
    setError(null);
    setPings({});

    api.isElevated().then(setElevated).catch(() => {});
    api.currentRegion().then(setApplied).catch(() => {});

    try {
      const r = await api.listRegions();
      setRegions(r);
      void pingAll(r);
    } catch (err) {
      setError(formatErr(err));
    } finally {
      setLoading(false);
    }
  }

  async function pingAll(rs: Region[]) {
    setPings(Object.fromEntries(rs.map(r => [r.region_code, "pinging" as PingState])));
    await Promise.all(rs.map(async (r) => {
      try {
        const ms = await api.pingRegion(r.dualstack);
        setPings(prev => ({ ...prev, [r.region_code]: ms === null ? "failed" : { ms } }));
      } catch {
        setPings(prev => ({ ...prev, [r.region_code]: "failed" }));
      }
    }));
  }

  async function onApply(code: string) {
    setBusyRegion(code);
    setError(null);
    try {
      const a = await api.applyRegion(code);
      setApplied(a);
      setNotice("Region changed. Restart Dead by Daylight for it to take effect.");
    } catch (err) {
      setError(formatErr(err));
    } finally {
      setBusyRegion(null);
    }
  }

  async function onRevert() {
    setBusyRegion("__revert__");
    setError(null);
    try {
      const a = await api.revert();
      setApplied(a);
    } catch (err) {
      setError(formatErr(err));
    } finally {
      setBusyRegion(null);
    }
  }

  function toggleSort(key: SortKey) {
    if (sortKey === key) setSortDir(d => (d === "asc" ? "desc" : "asc"));
    else { setSortKey(key); setSortDir("asc"); }
  }

  const sorted = useMemo(() => {
    const pingScore = (code: string): number => {
      const p = pings[code];
      if (typeof p === "object") return p.ms;
      return Number.POSITIVE_INFINITY;
    };
    const cmp = (a: Region, b: Region): number => {
      let v = 0;
      if (sortKey === "ping") v = pingScore(a.region_code) - pingScore(b.region_code);
      else v = a[sortKey].localeCompare(b[sortKey]);
      return sortDir === "asc" ? v : -v;
    };
    return [...regions].sort(cmp);
  }, [regions, pings, sortKey, sortDir]);

  return (
    <div className="relative z-10 flex h-screen flex-col">
      {error && (
        <div className="bg-destructive/20 px-6 py-2 text-xs text-destructive-foreground">
          {error}
        </div>
      )}
      {notice && (
        <div className="bg-emerald-950/40 px-6 py-2 text-xs text-emerald-300">
          {notice}
        </div>
      )}
      <header className="relative px-6 pt-5 pb-4">
        <div className="flex items-start justify-between gap-4">
          <div>
            <h1 className="font-display text-[34px] leading-none text-blood text-shadow-blood">
              DEAD BY DAYLIGHT
            </h1>
            <p className="mt-1 text-[10px] uppercase tracking-[0.5em] text-muted-foreground">
              Region Changer
            </p>
          </div>
          <div className="flex flex-col items-end gap-1.5">
            {elevated === false && (
              <div className="flex items-center gap-1.5 border border-amber-700/60 bg-amber-950/40 px-2 py-1 text-[11px] uppercase tracking-wider text-amber-400">
                <ShieldAlert className="h-3 w-3" />
                Admin required
              </div>
            )}
            {applied?.region_code ? (
              <>
                <div className="flex items-center gap-1.5 border border-emerald-700/60 bg-emerald-950/40 px-2 py-1 text-[11px] uppercase tracking-wider text-emerald-400">
                  <CheckCircle2 className="h-3 w-3" />
                  {applied.region_code}
                </div>
                <div className="flex items-center gap-1 text-[10px] text-muted-foreground" title="This redirects all AWS GameLift hostnames. Other GameLift-backed games will also route to this region until you click Revert.">
                  <Info className="h-2.5 w-2.5" />
                  Affects all GameLift games
                </div>
              </>
            ) : (
              <div className="border border-border bg-muted px-2 py-1 text-[11px] uppercase tracking-wider text-muted-foreground">
                No region set
              </div>
            )}
          </div>
        </div>
      </header>

      <div className="flex items-center gap-2 border-b border-border/40 bg-card/30 px-6 py-2.5">
        <Button variant="outline" size="sm" onClick={refresh} disabled={loading}
          className="h-8 border-border bg-transparent text-xs uppercase tracking-wider text-muted-foreground transition-colors hover:border-blood/60 hover:bg-blood/10 hover:text-foreground">
          <RefreshCw className={cn("mr-2 h-3 w-3", loading && "animate-spin")} />
          Refresh
        </Button>
        <Button variant="outline" size="sm" onClick={() => pingAll(regions)} disabled={loading || regions.length === 0}
          className="h-8 border-border bg-transparent text-xs uppercase tracking-wider text-muted-foreground transition-colors hover:border-blood/60 hover:bg-blood/10 hover:text-foreground">
          <Activity className="mr-2 h-3 w-3" />
          Re-ping
        </Button>
        <div className="flex-1" />
        <Button size="sm" onClick={onRevert} disabled={!applied?.region_code || busyRegion !== null}
          className="h-8 bg-blood text-xs uppercase tracking-wider text-white hover:bg-blood/80 disabled:bg-muted disabled:text-muted-foreground">
          <Undo2 className="mr-2 h-3 w-3" />
          {busyRegion === "__revert__" ? "Reverting" : "Revert"}
        </Button>
      </div>

      <div className="flex-1 min-h-0">
        <ScrollArea className="h-full">
          {loading && regions.length === 0 ? (
            <div className="p-6 text-sm text-muted-foreground">Loading regions...</div>
          ) : (
            <Table className="border-separate border-spacing-0 table-fixed">
              <TableHeader>
                <TableRow className="border-0 hover:bg-transparent">
                  <SortHeader label="Region" active={sortKey === "pretty_name"} dir={sortDir} onClick={() => toggleSort("pretty_name")} className="w-[40%] pl-6" />
                  <SortHeader label="Code" active={sortKey === "region_code"} dir={sortDir} onClick={() => toggleSort("region_code")} className="w-[25%]" />
                  <SortHeader label="Ping" active={sortKey === "ping"} dir={sortDir} onClick={() => toggleSort("ping")} className="w-[15%]" />
                  <TableHead className="w-[20%] bg-black/40" />
                </TableRow>
              </TableHeader>
              <TableBody>
                {sorted.map(r => {
                  const isActive = r.region_code === applied?.region_code;
                  const isBusy = busyRegion === r.region_code;
                  return (
                    <TableRow
                      key={r.region_code}
                      className={cn(
                        "border-0 transition-colors even:bg-white/[0.015]",
                        isActive ? "bg-blood/[0.08] hover:bg-blood/[0.12] even:bg-blood/[0.08]" : "hover:bg-card/60"
                      )}
                    >
                      <TableCell className={cn("py-2 pl-6 font-medium", isActive && "text-blood")}>
                        {r.pretty_name}
                      </TableCell>
                      <TableCell className="py-2">
                        <code className="whitespace-nowrap font-mono text-[11px] text-muted-foreground">
                          {r.region_code}
                        </code>
                      </TableCell>
                      <TableCell className="py-2"><Ping state={pings[r.region_code]} /></TableCell>
                      <TableCell className="py-2 text-right pr-6">
                        <Button
                          size="sm"
                          disabled={busyRegion !== null || isActive}
                          onClick={() => onApply(r.region_code)}
                          className={cn(
                            "h-7 px-3 text-[11px] uppercase tracking-wider transition-colors",
                            isActive
                              ? "bg-emerald-900/40 text-emerald-400 hover:bg-emerald-900/40"
                              : "bg-blood text-white shadow-sm hover:bg-red-500 hover:shadow-[0_0_12px_hsl(var(--blood)/0.5)]"
                          )}
                        >
                          {isBusy ? "..." : isActive ? "Active" : "Use"}
                        </Button>
                      </TableCell>
                    </TableRow>
                  );
                })}
              </TableBody>
            </Table>
          )}
        </ScrollArea>
      </div>

      <footer className="bg-black/60 px-6 py-2.5 text-[11px] text-muted-foreground">
        <div className="flex items-center justify-between">
          <div className="flex items-center gap-3">
            <span className="font-mono">v{APP_VERSION}</span>
            <button
              type="button"
              onClick={() => openLink("https://ko-fi.com/wth", setError, setNotice)}
              className="inline-flex items-center gap-1.5 text-muted-foreground transition-colors hover:text-foreground"
            >
              <Coffee className="h-3 w-3" />
              Ko-fi
            </button>
          </div>
          <span>
            Made with{" "}
            <Heart className="inline h-3 w-3 -translate-y-px text-blood" />
            {" "}by{" "}
            <button
              type="button"
              onClick={() => openLink("https://wth.gg?utm_source=dbd-region-changer&utm_medium=app&utm_campaign=footer", setError, setNotice)}
              className="font-semibold text-foreground hover:text-blood"
            >
              Wraith
            </button>
          </span>
        </div>
      </footer>
    </div>
  );
}

function SortHeader({
  label, active, dir, onClick, className,
}: {
  label: string; active: boolean; dir: SortDir; onClick: () => void; className?: string;
}) {
  const Icon = !active ? ArrowUpDown : dir === "asc" ? ArrowUp : ArrowDown;
  return (
    <TableHead
      onClick={onClick}
      className={cn(
        "cursor-pointer select-none bg-black/40 text-[10px] uppercase tracking-[0.15em] text-muted-foreground transition-colors hover:text-blood",
        className
      )}
    >
      <span className="inline-flex items-center gap-1.5">
        {label}
        <Icon className={cn("h-3 w-3", active ? "text-blood" : "opacity-40")} />
      </span>
    </TableHead>
  );
}

function Ping({ state }: { state: PingState | undefined }) {
  if (!state || state === "idle") return <span className="font-mono text-muted-foreground">-</span>;
  if (state === "pinging") return <span className="font-mono text-muted-foreground">···</span>;
  if (state === "failed") return <span className="font-mono text-xs text-amber-500">Timeout</span>;
  const ms = state.ms;
  const cls = ms < 80 ? "text-emerald-400" : ms < 180 ? "text-amber-400" : "text-red-500";
  return <span className={cn("font-mono text-sm", cls)}>{ms} <span className="text-[10px] opacity-60">ms</span></span>;
}

async function openLink(url: string, setError: (s: string | null) => void, setNotice: (s: string | null) => void) {
  try {
    await api.openUrl(url);
  } catch (e) {
    try {
      await navigator.clipboard.writeText(url);
      setNotice(`Could not open browser. URL copied to clipboard.`);
    } catch {
      setError(`Could not open or copy URL: ${formatErr(e)}`);
    }
  }
}

function formatErr(e: unknown): string {
  if (e && typeof e === "object" && "message" in e) return String((e as { message: unknown }).message);
  return String(e);
}
