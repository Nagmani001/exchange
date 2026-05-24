"use client";

import Link from "next/link";
import { useCallback, useEffect, useMemo, useState } from "react";
import { toast } from "@repo/ui/lib/toast";
import { authClient } from "@/lib/auth";
import {
  createOrder,
  getBalances,
  getDepth,
  getTicker,
  type BalanceEntry,
} from "../utils/httpClient";
import {
  describeOrderResult,
  extractApiErrorMessage,
  fmtOrderPrice,
  fmtOrderQty,
  getAvailable,
  parseMarket,
  resolveMarketOrderPrice,
  validateOrderInput,
  type OrderSide,
  type OrderType,
} from "../utils/orderUtils";

export function SwapUI({ market }: { market: string }) {
  const { data: session, isPending } = authClient.useSession();
  const { baseAsset, quoteAsset } = parseMarket(market);

  const [activeTab, setActiveTab] = useState<OrderSide>("buy");
  const [type, setType] = useState<OrderType>("limit");
  const [price, setPrice] = useState("");
  const [quantity, setQuantity] = useState("");
  const [submitting, setSubmitting] = useState(false);
  const [balances, setBalances] = useState<BalanceEntry[]>([]);
  const [lastPrice, setLastPrice] = useState<string | null>(null);

  const isAuthed = !!session?.user;

  const loadBalances = useCallback(async () => {
    if (!session?.user) return;
    try {
      const data = await getBalances();
      setBalances(data.balances);
    } catch {
      setBalances([]);
    }
  }, [session?.user]);

  useEffect(() => {
    loadBalances();
  }, [loadBalances, submitting]);

  useEffect(() => {
    getTicker(market)
      .then((t) => setLastPrice(t.lastPrice))
      .catch(() => setLastPrice(null));
  }, [market]);

  const quoteAvailable = useMemo(
    () => getAvailable(balances, quoteAsset),
    [balances, quoteAsset],
  );
  const baseAvailable = useMemo(
    () => getAvailable(balances, baseAsset!),
    [balances, baseAsset],
  );

  const displayBalance =
    activeTab === "buy"
      ? `${quoteAvailable.toLocaleString(undefined, { maximumFractionDigits: 2 })} ${quoteAsset}`
      : `${baseAvailable.toLocaleString(undefined, { maximumFractionDigits: 8 })} ${baseAsset}`;

  const notionalEstimate = useMemo(() => {
    const qty = Number(quantity);
    if (!Number.isFinite(qty) || qty <= 0) return null;
    const px = type === "limit" ? Number(price) : Number(lastPrice);
    if (!Number.isFinite(px) || px <= 0) return null;
    return `≈ ${(qty * px).toLocaleString(undefined, { maximumFractionDigits: 2 })} ${quoteAsset}`;
  }, [quantity, price, type, lastPrice, quoteAsset]);

  async function placeOrder() {
    if (!session?.user) return;

    const qty = Number(quantity);
    if (!Number.isFinite(qty) || qty <= 0) {
      toast.error("Enter a valid quantity");
      return;
    }

    let orderPrice = Number(price);
    let executionPrice: number | undefined;

    if (type === "market") {
      try {
        const depth = await getDepth(market);
        executionPrice = resolveMarketOrderPrice(activeTab, depth, lastPrice);
        orderPrice = executionPrice;
      } catch (e) {
        toast.error(
          e instanceof Error ? e.message : "Could not fetch market price",
        );
        return;
      }
    } else if (!Number.isFinite(orderPrice) || orderPrice <= 0) {
      toast.error("Enter a valid limit price");
      return;
    }

    const validationError = validateOrderInput({
      side: activeTab,
      type,
      price: String(orderPrice),
      quantity,
      balances,
      market,
      executionPrice,
    });
    if (validationError) {
      toast.error(validationError);
      return;
    }

    setSubmitting(true);
    try {
      const result = await createOrder({
        market,
        price: fmtOrderPrice(orderPrice),
        quantity: fmtOrderQty(qty),
        side: activeTab,
        userId: session.user.id,
      });

      const message = describeOrderResult({
        side: activeTab,
        type,
        market,
        requestedQty: qty,
        result,
      });

      toast.success(message);

      setQuantity("");
      if (type === "market") {
        setPrice("");
      }
      await loadBalances();
    } catch (e) {
      toast.error(extractApiErrorMessage(e));
    } finally {
      setSubmitting(false);
    }
  }

  return (
    <div className="h-full bg-[#090d14] p-3">
      <div className="overflow-hidden rounded-2xl border border-[#1a2232] bg-[#0d1320] shadow-[0_8px_24px_rgba(0,0,0,0.35)]">
        <div className="grid grid-cols-2 border-b border-[#1a2232]">
          <BuyButton activeTab={activeTab} setActiveTab={setActiveTab} />
          <SellButton activeTab={activeTab} setActiveTab={setActiveTab} />
        </div>

        <div className="p-4">
          <div className="mb-4 inline-flex rounded-lg border border-[#1d2a3d] bg-[#0a1019] p-1">
            <LimitButton type={type} setType={setType} />
            <MarketButton type={type} setType={setType} />
          </div>

          <div className="mb-3 flex items-center justify-between text-[12px]">
            <p className="text-[#8ea0ba]">Available Balance</p>
            <p className="font-semibold text-[#e6edf7]">
              {isAuthed ? displayBalance : "—"}
            </p>
          </div>

          <div className="space-y-3">
            <Field
              label={type === "market" ? "Price (market)" : "Price"}
              value={
                type === "market"
                  ? lastPrice
                    ? `~${Number(lastPrice).toFixed(2)}`
                    : "Best available"
                  : price
              }
              onChange={setPrice}
              disabled={type === "market" || !isAuthed}
              hint={
                type === "market"
                  ? "Executes at best bid/ask on the book"
                  : undefined
              }
            />
            <Field
              label={`Quantity (${baseAsset})`}
              value={quantity}
              onChange={setQuantity}
              disabled={!isAuthed}
            />
          </div>

          <div className="mt-2 flex justify-end">
            <p className="text-xs text-[#8ea0ba]">
              {notionalEstimate ?? `≈ 0.00 ${quoteAsset}`}
            </p>
          </div>

          {isPending ? (
            <button
              disabled
              className="mt-4 h-12 w-full rounded-xl bg-[#151f2f] text-[#8ea0ba]"
            >
              Loading…
            </button>
          ) : isAuthed ? (
            <button
              type="button"
              onClick={placeOrder}
              disabled={submitting || !quantity || (type === "limit" && !price)}
              className={`mt-4 h-12 w-full rounded-xl text-base font-semibold text-[#00140f] transition active:scale-[0.99] disabled:cursor-not-allowed disabled:opacity-60 ${
                activeTab === "buy"
                  ? "bg-[#0abf8a] hover:bg-[#0fce96]"
                  : "bg-[#e35d66] text-[#22070b] hover:bg-[#ed6b74]"
              }`}
            >
              {submitting
                ? "Placing…"
                : type === "market"
                  ? activeTab === "buy"
                    ? "Market buy"
                    : "Market sell"
                  : activeTab === "buy"
                    ? "Buy"
                    : "Sell"}
            </button>
          ) : (
            <Link
              href="/signin"
              className="mt-4 flex h-12 w-full items-center justify-center rounded-xl bg-[#2b6cf0] text-base font-semibold text-white hover:opacity-90"
            >
              Sign in to trade
            </Link>
          )}
        </div>
      </div>
    </div>
  );
}

function LimitButton({
  type,
  setType,
}: {
  type: OrderType;
  setType: (t: OrderType) => void;
}) {
  return (
    <button
      className={`rounded-md px-3 py-1.5 text-sm font-medium transition ${
        type === "limit"
          ? "bg-[#1a2a41] text-[#dfe8f6]"
          : "text-[#8ea0ba] hover:text-[#cdd8ea]"
      }`}
      onClick={() => setType("limit")}
    >
      Limit
    </button>
  );
}

function MarketButton({
  type,
  setType,
}: {
  type: OrderType;
  setType: (t: OrderType) => void;
}) {
  return (
    <button
      className={`rounded-md px-3 py-1.5 text-sm font-medium transition ${
        type === "market"
          ? "bg-[#1a2a41] text-[#dfe8f6]"
          : "text-[#8ea0ba] hover:text-[#cdd8ea]"
      }`}
      onClick={() => setType("market")}
    >
      Market
    </button>
  );
}

function BuyButton({
  activeTab,
  setActiveTab,
}: {
  activeTab: OrderSide;
  setActiveTab: (t: OrderSide) => void;
}) {
  return (
    <button
      className={`h-12 text-sm font-semibold transition ${
        activeTab === "buy"
          ? "bg-[#0e2a24] text-[#0fd19a]"
          : "bg-transparent text-[#8ea0ba] hover:bg-[#131e2e]"
      }`}
      onClick={() => setActiveTab("buy")}
    >
      Buy
    </button>
  );
}

function SellButton({
  activeTab,
  setActiveTab,
}: {
  activeTab: OrderSide;
  setActiveTab: (t: OrderSide) => void;
}) {
  return (
    <button
      className={`h-12 text-sm font-semibold transition ${
        activeTab === "sell"
          ? "bg-[#331920] text-[#ff4d5e]"
          : "bg-transparent text-[#8ea0ba] hover:bg-[#131e2e]"
      }`}
      onClick={() => setActiveTab("sell")}
    >
      Sell
    </button>
  );
}

function Field({
  label,
  value,
  onChange,
  disabled,
  hint,
}: {
  label: string;
  value: string;
  onChange: (value: string) => void;
  disabled: boolean;
  hint?: string;
}) {
  return (
    <div>
      <p className="mb-1.5 text-xs text-[#8ea0ba]">{label}</p>
      <input
        step="0.01"
        placeholder="0"
        className="h-12 w-full rounded-xl border border-[#1d2a3d] bg-[#0a1019] px-4 text-right text-[34px] leading-none text-[#dfe8f6] placeholder:text-[#607089] focus:border-[#2b6cf0] focus:outline-none disabled:opacity-50"
        type="text"
        value={value}
        onChange={(e) => onChange(e.target.value)}
        disabled={disabled}
        readOnly={disabled && value.startsWith("~")}
      />
      {hint && <p className="mt-1 text-[10px] text-[#72839e]">{hint}</p>}
    </div>
  );
}
