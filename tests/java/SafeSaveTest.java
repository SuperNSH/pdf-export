package dev.supernsh.nsh.pdf;

import java.io.ByteArrayInputStream;
import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.util.Arrays;

public final class SafeSaveTest {
    private enum Fault {
        NONE,
        REFUSED,
        HALFWAY,
        ON_CLOSE
    }

    private static final class Fake implements SafeSave.Document {
        byte[] content;
        Long reported;
        boolean unreadable;
        boolean deleted;
        Fault fault = Fault.NONE;

        Fake(String content) {
            this.content = bytes(content);
        }

        @Override
        public long size() {
            return reported == null ? content.length : reported;
        }

        @Override
        public InputStream read() throws IOException {
            if (unreadable) {
                throw new IOException("unreadable");
            }
            return new ByteArrayInputStream(content);
        }

        @Override
        public OutputStream rewrite() throws IOException {
            Fault now = fault;
            fault = Fault.NONE;
            if (now == Fault.REFUSED) {
                throw new IOException("refused");
            }
            content = new byte[0];
            return new OutputStream() {
                private final ByteArrayOutputStream written = new ByteArrayOutputStream();

                @Override
                public void write(int value) throws IOException {
                    write(new byte[] {(byte) value}, 0, 1);
                }

                @Override
                public void write(byte[] buffer, int offset, int length) throws IOException {
                    int kept = now == Fault.HALFWAY ? length / 2 : length;
                    written.write(buffer, offset, kept);
                    content = written.toByteArray();
                    if (now == Fault.HALFWAY) {
                        throw new IOException("disk full");
                    }
                }

                @Override
                public void close() throws IOException {
                    if (now == Fault.ON_CLOSE) {
                        content = new byte[0];
                        throw new IOException("upload failed");
                    }
                }
            };
        }

        @Override
        public void delete() {
            deleted = true;
        }
    }

    private static byte[] bytes(String text) {
        return text.getBytes(StandardCharsets.UTF_8);
    }

    private static void check(boolean holds, String what) {
        if (!holds) {
            throw new AssertionError(what);
        }
    }

    private static void kept(Fake document, String content, String what) {
        check(!document.deleted, what + ": the document was deleted");
        check(Arrays.equals(document.content, bytes(content)), what + ": the content changed");
    }

    public static void main(String[] arguments) throws IOException {
        File folder = Files.createTempDirectory("safe-save").toFile();

        Fake saved = new Fake("");
        check(SafeSave.save(saved, bytes("new"), folder), "a save into a new document works");
        kept(saved, "new", "new document");

        Fake replaced = new Fake("the old report");
        check(SafeSave.save(replaced, bytes("new"), folder), "a replacement works");
        kept(replaced, "new", "replacement");

        for (Fault fault : new Fault[] {Fault.REFUSED, Fault.HALFWAY, Fault.ON_CLOSE}) {
            Fake old = new Fake("the old report");
            old.fault = fault;
            check(!SafeSave.save(old, bytes("new"), folder), fault + ": the failure is reported");
            kept(old, "the old report", fault + " on an old document");

            Fake empty = new Fake("");
            empty.fault = fault;
            check(!SafeSave.save(empty, bytes("new"), folder), fault + ": the failure is reported");
            check(empty.deleted, fault + ": the empty new document is removed");
        }

        Fake cancelled = new Fake("the old report");
        SafeSave.discard(cancelled);
        kept(cancelled, "the old report", "cancel over an old document");

        Fake unsized = new Fake("the old report");
        unsized.reported = -1L;
        SafeSave.discard(unsized);
        kept(unsized, "the old report", "cancel over a document of unknown size");

        Fake unsure = new Fake("the old report");
        unsure.reported = -1L;
        unsure.unreadable = true;
        SafeSave.discard(unsure);
        kept(unsure, "the old report", "cancel over a document nothing is known about");
        unsure.fault = Fault.REFUSED;
        check(!SafeSave.save(unsure, bytes("new"), folder), "the failure is reported");
        kept(unsure, "the old report", "failed write over a document nothing is known about");

        Fake understated = new Fake("the old report");
        understated.reported = 0L;
        SafeSave.discard(understated);
        kept(understated, "the old report", "cancel over a document that claims to be empty");

        Fake hidden = new Fake("the old report");
        hidden.unreadable = true;
        check(!SafeSave.save(hidden, bytes("new"), folder), "content that cannot be kept stays");
        kept(hidden, "the old report", "unreadable old document");

        Fake fresh = new Fake("");
        SafeSave.discard(fresh);
        check(fresh.deleted, "cancel removes the empty new document");

        check(folder.list().length == 0, "no backup stays behind");
        check(folder.delete(), "the scratch folder goes");
        System.out.println("SafeSave: all checks passed");
    }
}
