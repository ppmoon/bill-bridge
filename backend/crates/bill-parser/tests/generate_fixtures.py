#!/usr/bin/env python3
"""Generate synthetic, PII-free golden fixtures for bill-parser."""

from __future__ import annotations

import os
from pathlib import Path

ROOT = Path(__file__).resolve().parent / "fixtures"


def escape_pdf(text: str) -> str:
    return text.replace("\\", "\\\\").replace("(", "\\(").replace(")", "\\)")


def build_pdf(pages: list[list[tuple[int, int, str]]]) -> bytes:
    objects: list[bytes] = []
    page_count = len(pages)
    font_id = 3 + page_count * 2
    kids = " ".join(f"{3 + i * 2} 0 R" for i in range(page_count))
    objects.append(b"<< /Type /Catalog /Pages 2 0 R >>")
    objects.append(f"<< /Type /Pages /Kids [{kids}] /Count {page_count} >>".encode())
    for i, draws in enumerate(pages):
        page_id = 3 + i * 2
        content_id = page_id + 1
        objects.append(
            (
                f"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] "
                f"/Contents {content_id} 0 R /Resources << /Font << /F1 {font_id} 0 R >> >> >>"
            ).encode()
        )
        stream = ["BT", "/F1 10 Tf"]
        for x, y, text in draws:
            stream.append(f"1 0 0 1 {x} {y} Tm ({escape_pdf(text)}) Tj")
        stream.append("ET")
        body = "\n".join(stream) + "\n"
        objects.append(f"<< /Length {len(body)} >>\nstream\n{body}endstream".encode())
    objects.append(b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>")

    out = bytearray(b"%PDF-1.4\n")
    offsets = [0]
    for idx, obj in enumerate(objects, start=1):
        offsets.append(len(out))
        out.extend(f"{idx} 0 obj\n".encode())
        out.extend(obj)
        out.extend(b"\nendobj\n")
    xref_pos = len(out)
    out.extend(f"xref\n0 {len(objects) + 1}\n".encode())
    out.extend(b"0000000000 65535 f \n")
    for off in offsets[1:]:
        out.extend(f"{off:010} 00000 n \n".encode())
    out.extend(
        f"trailer\n<< /Size {len(objects) + 1} /Root 1 0 R >>\nstartxref\n{xref_pos}\n%%EOF\n".encode()
    )
    return bytes(out)


def header_row(y: int) -> list[tuple[int, int, str]]:
    return [
        (40, y, "Date"),
        (130, y, "Description"),
        (340, y, "Debit"),
        (410, y, "Credit"),
        (490, y, "Balance"),
    ]


def money(minor: int) -> str:
    sign = "-" if minor < 0 else ""
    minor = abs(minor)
    return f"{sign}{minor // 100}.{minor % 100:02d}"


def bank_pages(rows: list[dict], opening: int, closing: int, wrap: bool) -> list[list[tuple[int, int, str]]]:
    pages: list[list[tuple[int, int, str]]] = []
    page: list[tuple[int, int, str]] = [
        (40, 810, "Synthetic Bank Statement"),
        (40, 796, f"Opening Balance {money(opening)}"),
        (40, 782, f"Closing Balance {money(closing)}"),
    ]
    y = 760
    page.extend(header_row(y))
    y -= 16
    page_index = 0
    for idx, row in enumerate(rows):
        if y < 80:
            page.append((40, 50, "Page Total"))
            pages.append(page)
            page_index += 1
            page = [(40, 810, "Synthetic Bank Statement")]
            y = 790
            page.extend(header_row(y))
            y -= 16
        page.append((40, y, row["date"]))
        page.append((130, y, row["desc"]))
        if row["dir"] == "out":
            page.append((340, y, money(row["amount"])))
        else:
            page.append((410, y, money(row["amount"])))
        page.append((490, y, money(row["balance"])))
        y -= 16
        if wrap and idx == 2:
            page.append((130, y, "wrapped memo line for grocery"))
            y -= 16
    page.append((40, 50, "Page Total"))
    pages.append(page)
    return pages


def ledger_rows(flip_seq: int | None) -> tuple[list[dict], int, int]:
    opening = 1_000_000  # 10000.00
    specs = [
        ("2026-01-02", "Coffee Shop", "out", 1800),
        ("2026-01-03", "Payroll", "in", 500_000),
        ("2026-01-04", "Grocery Mart", "out", 12_345),
    ]
    # 20 downstream rows after the 123.45 grocery line
    for i in range(20):
        day = 5 + i
        specs.append((f"2026-01-{day:02d}", f"Merchant {i+1:02d}", "out" if i % 2 == 0 else "in", 1000 + i * 10))
    rows = []
    balance = opening
    for seq, (date, desc, direction, amount) in enumerate(specs):
        signed_dir = direction
        if flip_seq is not None and seq == flip_seq:
            signed_dir = "in" if direction == "out" else "out"
        # printed balances follow the TRUE original direction, not the flipped parse
        if direction == "out":
            balance -= amount
        else:
            balance += amount
        rows.append(
            {
                "date": date,
                "desc": desc,
                "dir": signed_dir,
                "amount": amount,
                "balance": balance,
            }
        )
    return rows, opening, balance


def write(path: Path, data: bytes | str) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    if isinstance(data, str):
        path.write_text(data, encoding="utf-8")
    else:
        path.write_bytes(data)


WECHAT = """微信支付账单明细
微信昵称：[合成用户]
起始时间：[2026-01-01 00:00:00] 终止时间：[2026-01-31 23:59:59]
导出类型：[全部]
导出时间：[2026-02-01 10:00:00]
备注1
备注2
备注3
备注4
备注5
备注6
备注7
备注8
备注9
备注10
----------------------微信支付账单明细列表--------------------
交易时间,交易类型,交易对方,商品,收/支,金额(元),支付方式,当前状态,交易单号,商户单号,备注
2026-01-02 12:00:00,商户消费,咖啡店甲,拿铁,支出,¥18.00,零钱,支付成功,wx-syn-001,m-001,/
2026-01-02 18:30:00,商户消费,咖啡店甲,美式,支出,¥18.00,零钱,支付成功,wx-syn-002,m-002,/
2026-01-03 09:00:00,转账,合成好友,微信转账,收入,¥50.00,零钱,支付成功,wx-syn-003,m-003,/
2026-01-04 11:00:00,商户消费,关闭商户,取消订单,支出,¥9.90,零钱,交易关闭,wx-syn-004,m-004,/
2026-01-05 08:00:00,零钱充值,银行,充值,不计收支,¥100.00,零钱,支付成功,wx-syn-005,m-005,/
----------------------微信支付账单明细列表--------------------
合计,5
"""

ALIPAY = """------------------------------------------------------------------------------------
导出信息：
姓名：[合成用户]
支付宝账户：[synthetic]
起始时间：[2026-01-01 00:00:00]    终止时间：[2026-01-31 23:59:59]
导出交易类型：[全部]
导出时间：[2026-02-01]
共4笔记录
收入：1笔 20.00元
支出：3笔 45.00元
------------------------支付宝电子客户回单------------------------
交易时间,交易分类,交易对方,对方账号,商品说明,收/支,金额,收/付款方式,交易状态,交易订单号,商家订单号,备注,
2026-01-06 10:00:00,餐饮美食,面馆乙,/,牛肉面,支出,15.00,余额,交易成功,ali-syn-001,a-001,/
2026-01-07 10:00:00,交通出行,地铁,/,地铁出行,支出,6.00,余额,交易成功,ali-syn-002,a-002,/
2026-01-08 10:00:00,收入,合成雇主,/,兼职,收入,20.00,余额,交易成功,ali-syn-003,a-003,/
2026-01-09 10:00:00,日用百货,超市,/,日用品,支出,24.00,余额,退款失败,ali-syn-004,a-004,/
------------------------支付宝电子客户回单------------------------
共4笔记录
"""


def main() -> None:
    rows, opening, closing = ledger_rows(None)
    write(ROOT / "gf-01" / "balanced_bank.pdf", build_pdf(bank_pages(rows, opening, closing, True)))

    flipped, opening, closing = ledger_rows(2)
    write(ROOT / "gf-02" / "sign_flipped_bank.pdf", build_pdf(bank_pages(flipped, opening, closing, False)))

    write(ROOT / "gf-03" / "wechat.csv", WECHAT)
    write(ROOT / "gf-03" / "alipay.csv", ALIPAY)
    (ROOT / "gf-03").mkdir(parents=True, exist_ok=True)
    (ROOT / "gf-03" / "wechat_gb18030.csv").write_bytes(WECHAT.encode("gb18030"))

    wrap_rows, opening, closing = ledger_rows(None)
    write(ROOT / "gf-04" / "wrapped_description.pdf", build_pdf(bank_pages(wrap_rows, opening, closing, True)))
    write(
        ROOT / "gf-04" / "vision_acl.json",
        """{
  "institution": "Synthetic Vision Bank",
  "currency": "CNY",
  "opening_balance_raw": "10000.00",
  "closing_balance_raw": "9982.00",
  "has_printed_balance_column": true,
  "total_inflow": "999999.00",
  "total_outflow": "1.00",
  "calculated_balance": "0.00",
  "row_count": 99,
  "rows": [
    {
      "date": "2026-01-02",
      "description": "Coffee Shop",
      "amount_str": "18.00",
      "direction": "outflow",
      "printed_balance_str": "9982.00",
      "bbox": [100, 200, 4000, 800]
    }
  ]
}
""",
    )

    dup_csv = """日期,摘要,交易对手,金额,收/支,余额
2026-01-02,咖啡消费,咖啡店甲,18.00,支出,9982.00
2026-01-02,咖啡消费,咖啡店甲,18.00,支出,9964.00
2026-01-03,工资,合成雇主,100.00,收入,10064.00
合计,3
"""
    write(ROOT / "gf-05" / "same_day_duplicates.csv", dup_csv)

    write(ROOT / "gf-06" / "encrypted.pdf", b"%PDF-1.7\ntrailer\n<< /Encrypt 4 0 R /Root 1 0 R >>\n%%EOF\n")
    write(ROOT / "gf-06" / "malformed.pdf", b"%PDF-1.4\nthis is not a valid pdf body")
    write(ROOT / "gf-06" / "malformed.csv", '日期,金额\n"unterminated,12.00\n')
    write(
        ROOT / "gf-06" / "formula_descriptions.csv",
        '日期,摘要,金额,收/支\n2026-01-02,"=cmd|\'/C calc\'!A0",1.00,支出\n2026-01-03,"+SUM(1,2)",2.00,支出\n',
    )
    print(f"wrote fixtures under {ROOT}")


if __name__ == "__main__":
    main()
