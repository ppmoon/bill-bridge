import type { TextRedactionPolicyDto } from "../../shared/types/generated";

export function defaultTextPolicy(): TextRedactionPolicyDto {
  return {
    mask_bank_card: true,
    mask_id_number: true,
    mask_phone: true,
    mask_email: true,
    bank_card_keep_last: 4,
    custom_keywords: [],
  };
}
