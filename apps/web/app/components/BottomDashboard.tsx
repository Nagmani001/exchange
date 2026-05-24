"use client";

import Link from "next/link";
import { useCallback, useEffect, useMemo, useState } from "react";
import { ASSET_META, SUPPORTED_BALANCE_ASSETS } from "@repo/common/assets";
import { BalanceEntry, getBalances } from "../utils/httpClient";

type BottomTab =
  | "Balances"
  | "Open Orders"
  | "TWAP"
  | "Fill History"
  | "Order History"
  | "Position History"
  | "Funding History";

const TABS: BottomTab[] = [
  "Balances",
  "Open Orders",
  "TWAP",
  "Fill History",
  "Order History",
  "Position History",
  "Funding History",
];

function formatAvailable(asset: string, available: number) {
  const value = available.toLocaleString(undefined, {
    maximumFractionDigits: asset === "USDC" ? 2 : 8,
  });
  if (asset === "USDC") return `$${value}`;
  return `${value} ${asset}`;
}

export function BottomDashboard() {
  const [tab, setTab] = useState<BottomTab>("Balances");
  const [hideZero, setHideZero] = useState(false);
  const [balances, setBalances] = useState<BalanceEntry[]>([]);
  const [loading, setLoading] = useState(true);

  const loadBalances = useCallback(async () => {
    try {
      const data = await getBalances();
      setBalances(data.balances);
    } catch {
      setBalances([]);
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    loadBalances();
    const id = setInterval(loadBalances, 5000);
    return () => clearInterval(id);
  }, [loadBalances]);

  const balanceMap = useMemo(() => {
    const map = new Map<string, BalanceEntry>();
    for (const b of balances) {
      map.set(b.asset, b);
    }
    return map;
  }, [balances]);

  const rows = useMemo(() => {
    return SUPPORTED_BALANCE_ASSETS.map((symbol) => {
      const entry = balanceMap.get(symbol);
      const available = Number(entry?.available ?? 0);
      const locked = Number(entry?.locked ?? 0);
      const total = available + locked;
      const meta = ASSET_META[symbol] ?? {
        name: symbol,
        color: "bg-[#2b3a52]",
      };
      return { symbol, available, locked, total, meta };
    }).filter((row) => !hideZero || row.total > 0);
  }, [balanceMap, hideZero]);

  const totalUsdc = useMemo(() => {
    const usdc = balanceMap.get("USDC");
    return Number(usdc?.available ?? 0) + Number(usdc?.locked ?? 0);
  }, [balanceMap]);

  const totalBalance = `$${totalUsdc.toLocaleString(undefined, {
    minimumFractionDigits: 2,
    maximumFractionDigits: 2,
  })}`;

  return (
    <div className="border-t border-[#1a2232] bg-[#0b1019]">
      <div className="flex items-center gap-2 px-3 py-2">
        {TABS.map((item) => (
          <button
            key={item}
            onClick={() => setTab(item)}
            className={`rounded px-2.5 py-1 text-xs font-medium transition ${
              tab === item
                ? "bg-[#182334] text-[#dfe8f6]"
                : "text-[#8ea0ba] hover:bg-[#121a28] hover:text-[#ced9ea]"
            }`}
          >
            {item}
          </button>
        ))}
      </div>

      <div className="border-t border-[#131a28] px-3 py-2">
        <div className="mb-2 flex items-center justify-between text-xs">
          <div className="text-[#8ea0ba]">
            <span className="mr-2">Your Balances</span>
            <span className="font-semibold text-[#dfe8f6]">{totalBalance}</span>
            {loading && (
              <span className="ml-2 text-[#72839e]">(updating…)</span>
            )}
          </div>
          <div className="flex items-center gap-4">
            <Link
              href="/claim"
              className="text-[11px] font-semibold text-[#4c96ff] hover:text-[#72adff]"
            >
              Claim funds
            </Link>
            <label className="flex items-center gap-2 text-[#8ea0ba]">
              <input
                type="checkbox"
                className="accent-[#2b6cf0]"
                checked={hideZero}
                onChange={(e) => setHideZero(e.target.checked)}
              />
              Hide zero balances
            </label>
          </div>
        </div>

        {tab === "Balances" ? (
          <div className="overflow-hidden rounded-lg border border-[#1a2232]">
            <div className="grid grid-cols-[2.2fr_1fr_1fr_1fr_220px] border-b border-[#1a2232] bg-[#0f1522] px-3 py-2 text-[11px] text-[#8ea0ba]">
              <div>Asset</div>
              <div className="text-right">Total Balance</div>
              <div className="text-right">Available Balance</div>
              <div className="text-right">Locked</div>
              <div />
            </div>
            {rows.length === 0 ? (
              <div className="px-3 py-8 text-center text-sm text-[#8295b0]">
                No balances to show.{" "}
                <Link href="/claim" className="text-[#4c96ff] hover:underline">
                  Claim funds
                </Link>
              </div>
            ) : (
              rows.map(({ symbol, available, locked, total, meta }) => (
                <div
                  key={symbol}
                  className="grid grid-cols-[2.2fr_1fr_1fr_1fr_220px] items-center border-b border-[#131a28] px-3 py-2 text-sm last:border-b-0"
                >
                  <div className="flex items-center gap-3">
                    <div
                      className={`flex h-7 w-7 items-center justify-center rounded-full text-[10px] font-bold text-[#09101a] ${meta.color}`}
                    >
                      {symbol[0]}
                    </div>
                    <div>
                      <div className="flex items-center gap-2 text-[#dfe8f6]">
                        <span>{meta.name}</span>
                        {meta.tag && (
                          <span className="rounded bg-[#163861] px-1.5 py-0.5 text-[10px] text-[#9ec1ff]">
                            {meta.tag}
                          </span>
                        )}
                      </div>
                      <div className="text-xs text-[#72839e]">{symbol}</div>
                    </div>
                  </div>
                  <div className="text-right text-[#dfe8f6]">
                    {formatAvailable(symbol, total)}
                  </div>
                  <div className="text-right text-[#dfe8f6]">
                    {formatAvailable(symbol, available)}
                  </div>
                  <div className="text-right text-[#dfe8f6]">
                    {formatAvailable(symbol, locked)}
                  </div>
                  <div className="flex items-center justify-end gap-4 text-sm font-semibold">
                    <Link
                      href="/claim"
                      className="text-[#4c96ff] hover:text-[#72adff]"
                    >
                      Claim
                    </Link>
                  </div>
                </div>
              ))
            )}
          </div>
        ) : (
          <div className="flex h-44 items-center justify-center rounded-lg border border-[#1a2232] bg-[#0f1522] text-sm text-[#8295b0]">
            {tab} panel coming soon
          </div>
        )}
      </div>
    </div>
  );
}
