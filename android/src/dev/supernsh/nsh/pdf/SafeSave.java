package dev.supernsh.nsh.pdf;

import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;

final class SafeSave {
    interface Document {
        long size();

        InputStream read() throws IOException;

        OutputStream rewrite() throws IOException;

        void delete();
    }

    private SafeSave() {}

    static boolean save(Document document, byte[] bytes, File folder) {
        boolean empty = isEmpty(document);
        File backup = empty ? null : copy(document, folder);
        if (!empty && backup == null && document.size() > 0) {
            return false;
        }
        boolean opened = false;
        boolean written = false;
        try (OutputStream out = document.rewrite()) {
            if (out != null) {
                opened = true;
                out.write(bytes);
                out.flush();
                written = true;
            }
        } catch (IOException | RuntimeException error) {
            written = false;
        }
        if (!written && empty) {
            document.delete();
        } else if (!written && opened && backup != null) {
            restore(document, backup);
        }
        if (backup != null) {
            backup.delete();
        }
        return written;
    }

    static void discard(Document document) {
        if (isEmpty(document)) {
            document.delete();
        }
    }

    private static boolean isEmpty(Document document) {
        long size = document.size();
        if (size > 0) {
            return false;
        }
        try (InputStream in = document.read()) {
            return in == null ? size == 0 : in.read() < 0;
        } catch (IOException | RuntimeException error) {
            return size == 0;
        }
    }

    private static File copy(Document document, File folder) {
        File backup = null;
        try (InputStream in = document.read()) {
            if (in == null) {
                return null;
            }
            backup = File.createTempFile("nsh-pdf-backup", ".pdf", folder);
            try (OutputStream out = new FileOutputStream(backup)) {
                pipe(in, out);
            }
            if (backup.length() > 0) {
                return backup;
            }
        } catch (IOException | RuntimeException error) {
            if (backup != null) {
                backup.delete();
            }
            return null;
        }
        backup.delete();
        return null;
    }

    private static void restore(Document document, File backup) {
        try (InputStream in = new FileInputStream(backup);
                OutputStream out = document.rewrite()) {
            if (out != null) {
                pipe(in, out);
            }
        } catch (IOException | RuntimeException ignored) {
            return;
        }
    }

    private static void pipe(InputStream in, OutputStream out) throws IOException {
        byte[] buffer = new byte[65536];
        int read;
        while ((read = in.read(buffer)) > 0) {
            out.write(buffer, 0, read);
        }
        out.flush();
    }
}
