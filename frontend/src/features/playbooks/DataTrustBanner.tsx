import type { DataTrustSummaryDto } from "../../shared/types/generated";

type DataTrustBannerProps = {
  trust: DataTrustSummaryDto;
  unverifiableCount: number;
  mismatchCount: number;
};

export function DataTrustBanner({
  trust,
  unverifiableCount,
  mismatchCount,
}: DataTrustBannerProps) {
  if (trust === "verified") {
    return (
      <section className="bb-trust-banner bb-trust-verified" aria-live="polite">
        <strong>✓ 数据已验证</strong>
        <span>所选账单均已通过确定性余额对账。</span>
      </section>
    );
  }
  if (trust === "contains_unverifiable") {
    return (
      <section className="bb-trust-banner bb-trust-unverifiable" aria-live="polite">
        <strong>? 部分账单无法验证</strong>
        <span>
          含 {unverifiableCount} 张无印刷余额列账单（如微信/支付宝），分析结果基于已解析行计算。此状态不会显示为已对平。
        </span>
      </section>
    );
  }
  return (
    <section className="bb-trust-banner bb-trust-mismatch" aria-live="polite">
      <strong>✕ 警告：所选范围含未对平账单</strong>
      <span>
        当前有 {mismatchCount} 张账单未对平，统计结果可能存在漏行或金额偏差，建议返回对账工作台修复。
      </span>
    </section>
  );
}
