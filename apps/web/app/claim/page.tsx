"use client";

import Link from "next/link";
import { useEffect, useState } from "react";
import { ASSET_META, SUPPORTED_BALANCE_ASSETS } from "@repo/common/assets";
import { authClient } from "@/lib/auth";
import { Button } from "@repo/ui/components/button";
import { toast } from "@repo/ui/lib/toast";
import { BalanceEntry, claimBalance, getBalances } from "../utils/httpClient";

export default function ClaimPage() {
  const { data: session, isPending } = authClient.useSession();
  const [asset, setAsset] = useState<string>("USDC");
  const [amount, setAmount] = useState("1000");
  const [submitting, setSubmitting] = useState(false);
  const [balances, setBalances] = useState<BalanceEntry[]>([]);

  useEffect(() => {
    if (!session?.user) return;
    getBalances()
      .then((data) => setBalances(data.balances))
      .catch(() => setBalances([]));
  }, [session?.user]);

  async function handleClaim() {
    const parsed = Number(amount);
    if (!Number.isFinite(parsed) || parsed <= 0) {
      toast.error("Enter a positive amount");
      return;
    }
    setSubmitting(true);
    try {
      const result = await claimBalance(asset, parsed);
      setBalances(result.balances);
      toast.success(`Added ${parsed} ${asset} to your balance`);
    } catch (e: unknown) {
      const message =
        e &&
        typeof e === "object" &&
        "response" in e &&
        e.response &&
        typeof e.response === "object" &&
        "data" in e.response &&
        e.response.data &&
        typeof e.response.data === "object" &&
        "message" in e.response.data
          ? String((e.response.data as { message: string }).message)
          : "Failed to claim balance";
      toast.error(message);
    } finally {
      setSubmitting(false);
    }
  }

  if (isPending) {
    return (
      <div className="exchange-shell flex flex-1 items-center justify-center">
        <div className="h-8 w-8 animate-pulse rounded-full border border-[var(--auth-border)] bg-[var(--auth-surface-strong)]" />
      </div>
    );
  }

  if (!session?.user) {
    return (
      <div className="exchange-shell flex flex-1 flex-col items-center justify-center gap-4 p-8">
        <p className="text-lg font-semibold text-[var(--auth-text)]">
          Sign in to claim test funds
        </p>
        <Button asChild>
          <Link href="/signin">Sign in</Link>
        </Button>
      </div>
    );
  }

  return (
    <div className="exchange-shell mx-auto flex w-full max-w-lg flex-col gap-6 p-8">
      <div>
        <h1 className="text-2xl font-bold text-[var(--auth-text)]">
          Claim funds
        </h1>
        <p className="mt-1 text-sm text-[var(--auth-text-muted)]">
          Add test balances for any supported asset. New accounts receive{" "}
          <strong>5,000 USDC</strong> on signup.
        </p>
      </div>

      <div className="rounded-2xl border border-[var(--auth-border)] bg-[var(--auth-surface)] p-6">
        <label className="mb-2 block text-sm font-medium text-[var(--auth-text)]">
          Asset
        </label>
        <select
          value={asset}
          onChange={(e) => setAsset(e.target.value)}
          className="mb-4 w-full rounded-xl border border-[var(--auth-border)] bg-[var(--auth-surface-strong)] px-3 py-2 text-sm text-[var(--auth-text)]"
        >
          {SUPPORTED_BALANCE_ASSETS.map((symbol) => (
            <option key={symbol} value={symbol}>
              {ASSET_META[symbol]?.name ?? symbol} ({symbol})
            </option>
          ))}
        </select>

        <label className="mb-2 block text-sm font-medium text-[var(--auth-text)]">
          Amount
        </label>
        <input
          type="number"
          min="0"
          step="any"
          value={amount}
          onChange={(e) => setAmount(e.target.value)}
          className="mb-6 w-full rounded-xl border border-[var(--auth-border)] bg-[var(--auth-surface-strong)] px-3 py-2 text-sm text-[var(--auth-text)]"
        />

        <Button
          type="button"
          disabled={submitting}
          onClick={handleClaim}
          className="w-full rounded-xl bg-[var(--auth-color-primary)] py-3 text-[var(--app-color-foreground)]"
        >
          {submitting ? "Claiming…" : "Get balance"}
        </Button>
      </div>

      {balances.length > 0 && (
        <div className="rounded-2xl border border-[var(--auth-border)] bg-[var(--auth-surface)] p-6">
          <h2 className="mb-3 text-sm font-semibold text-[var(--auth-text)]">
            Current balances
          </h2>
          <ul className="space-y-2 text-sm text-[var(--auth-text-muted)]">
            {balances.map((b) => (
              <li
                key={b.asset}
                className="flex justify-between border-b border-[var(--auth-border)] py-2 last:border-0"
              >
                <span>{b.asset}</span>
                <span className="font-mono text-[var(--auth-text)]">
                  {Number(b.available).toLocaleString()} available
                  {Number(b.locked) > 0
                    ? ` · ${Number(b.locked).toLocaleString()} locked`
                    : ""}
                </span>
              </li>
            ))}
          </ul>
        </div>
      )}

      <Link
        href="/markets"
        className="text-center text-sm text-[#4c96ff] hover:underline"
      >
        Back to markets
      </Link>
    </div>
  );
}
