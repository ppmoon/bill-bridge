import js from "@eslint/js";
import globals from "globals";
import reactHooks from "eslint-plugin-react-hooks";
import reactRefresh from "eslint-plugin-react-refresh";
import tseslint from "typescript-eslint";

const privacyAndMoneyGuardrails = {
  "no-restricted-syntax": [
    "error",
    {
      selector:
        "CallExpression[callee.name=/^(Number|parseFloat)$/] > MemberExpression[property.name='amount_minor']",
      message:
        "INV-03 禁止将 amount_minor 转为 JS Number，请使用 shared/format 基于 BigInt 格式化。",
    },
    {
      selector: "CallExpression[callee.name='parseFloat']",
      message: "INV-03 禁止使用 parseFloat 处理财务数值。",
    },
    {
      selector:
        "MemberExpression[object.name=/^(localStorage|sessionStorage|indexedDB)$/]",
      message: "INV-02 默认零落盘模式禁止使用浏览器持久化存储。",
    },
    {
      selector:
        "MemberExpression[property.name=/^(localStorage|sessionStorage|indexedDB)$/]",
      message: "INV-02 默认零落盘模式禁止使用浏览器持久化存储。",
    },
    {
      selector: "Identifier[name=/^(localStorage|sessionStorage|indexedDB)$/]",
      message: "INV-02 默认零落盘模式禁止使用浏览器持久化存储。",
    },
  ],
  "no-restricted-globals": [
    "error",
    {
      name: "parseFloat",
      message: "INV-03 禁止使用 parseFloat 处理财务数值。",
    },
    {
      name: "localStorage",
      message: "INV-02 默认零落盘模式禁止使用浏览器持久化存储。",
    },
    {
      name: "sessionStorage",
      message: "INV-02 默认零落盘模式禁止使用浏览器持久化存储。",
    },
    {
      name: "indexedDB",
      message: "INV-02 默认零落盘模式禁止使用浏览器持久化存储。",
    },
  ],
};

export default tseslint.config(
  {
    ignores: ["dist", "coverage", "playwright-report", "test-results"],
  },
  js.configs.recommended,
  ...tseslint.configs.recommended,
  {
    files: ["**/*.{ts,tsx}"],
    languageOptions: {
      ecmaVersion: 2022,
      globals: {
        ...globals.browser,
        ...globals.node,
      },
    },
    plugins: {
      "react-hooks": reactHooks,
      "react-refresh": reactRefresh,
    },
    rules: {
      ...reactHooks.configs.recommended.rules,
      "react-refresh/only-export-components": [
        "warn",
        { allowConstantExport: true },
      ],
      ...privacyAndMoneyGuardrails,
    },
  },
  {
    files: ["**/*.{js,mjs,cjs}"],
    languageOptions: {
      ecmaVersion: 2022,
      globals: {
        ...globals.node,
      },
    },
    rules: {
      ...privacyAndMoneyGuardrails,
    },
  },
);
