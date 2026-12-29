import { useRef, useState, type DragEvent } from "react";

const ACCEPT = ".csv,.txt,.pdf,.png,.jpg,.jpeg,text/csv,text/plain,application/pdf,image/png,image/jpeg";

type ImportDropzoneProps = {
  disabled: boolean;
  busy: boolean;
  onFile: (file: File) => void;
};

export function ImportDropzone({ disabled, busy, onFile }: ImportDropzoneProps) {
  const inputRef = useRef<HTMLInputElement>(null);
  const [dragging, setDragging] = useState(false);

  function takeFile(file: File | undefined) {
    if (file === undefined || disabled || busy) {
      return;
    }
    onFile(file);
  }

  function onDrop(event: DragEvent<HTMLDivElement>) {
    event.preventDefault();
    setDragging(false);
    takeFile(event.dataTransfer.files[0]);
  }

  return (
    <section className="bb-stage bb-dropzone-stage" aria-labelledby="import-heading">
      <h2 id="import-heading">导入账单</h2>
      <p>支持 CSV、文本、PDF、PNG / JPEG。原始文件仅在本地内存处理，绝不外发。</p>
      <div
        className={dragging ? "bb-dropzone bb-dropzone-active" : "bb-dropzone"}
        onDragOver={(event) => {
          event.preventDefault();
          setDragging(true);
        }}
        onDragLeave={() => setDragging(false)}
        onDrop={onDrop}
      >
        <p>将文件拖放到此处，或选择本地文件</p>
        <ul className="bb-promises">
          <li>本地纯内存 · 默认零落盘</li>
          <li>原始文件零上传</li>
          <li>AI 不碰数学运算</li>
        </ul>
        <button
          type="button"
          className="bb-btn bb-btn-primary"
          disabled={disabled || busy}
          onClick={() => inputRef.current?.click()}
        >
          {busy ? "正在导入…" : "选择文件"}
        </button>
        <input
          ref={inputRef}
          className="bb-file-input"
          type="file"
          accept={ACCEPT}
          disabled={disabled || busy}
          onChange={(event) => {
            takeFile(event.target.files?.[0]);
            event.target.value = "";
          }}
        />
      </div>
    </section>
  );
}
