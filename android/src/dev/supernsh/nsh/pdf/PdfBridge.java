package dev.supernsh.nsh.pdf;

import android.app.Activity;
import android.content.ContentResolver;
import android.content.Context;
import android.database.Cursor;
import android.net.Uri;
import android.os.Bundle;
import android.os.CancellationSignal;
import android.os.Handler;
import android.os.Looper;
import android.os.ParcelFileDescriptor;
import android.print.PageRange;
import android.print.PrintAttributes;
import android.print.PrintDocumentAdapter;
import android.print.PrintDocumentInfo;
import android.print.PrintJob;
import android.print.PrintJobInfo;
import android.print.PrintManager;
import android.provider.DocumentsContract;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.util.Map;
import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.TimeUnit;

public final class PdfBridge {
    private static final int OK = 0;
    private static final int CANCELLED = 1;
    private static final int FAILED = 2;
    private static final int NO_SERVICE = 3;
    private static final int NO_ACTIVITY = 4;
    private static final int TIMEOUT = 5;

    private static final Map<Long, Request> PENDING = new ConcurrentHashMap<>();

    private PdfBridge() {}

    private static final class Request {
        final CountDownLatch done = new CountDownLatch(1);
        volatile int result = FAILED;
        PrintJob job;

        void finish(int code) {
            if (done.getCount() == 0) {
                return;
            }
            result = code;
            done.countDown();
        }
    }

    public static int print(Activity activity, String path, String jobName, long key) {
        if (activity == null) {
            return NO_ACTIVITY;
        }
        PrintManager manager = (PrintManager) activity.getSystemService(Context.PRINT_SERVICE);
        if (manager == null) {
            return NO_SERVICE;
        }
        Request request = new Request();
        PENDING.put(key, request);
        try {
            request.job = manager.print(
                    jobName, new FileAdapter(path, jobName, request), new PrintAttributes.Builder().build());
        } catch (RuntimeException error) {
            PENDING.remove(key);
            return FAILED;
        }
        return OK;
    }

    public static int await(long key, long timeoutMillis) {
        Request request = PENDING.get(key);
        if (request == null) {
            return FAILED;
        }
        try {
            return request.done.await(timeoutMillis, TimeUnit.MILLISECONDS) ? request.result : TIMEOUT;
        } catch (InterruptedException error) {
            Thread.currentThread().interrupt();
            return FAILED;
        } finally {
            PENDING.remove(key);
        }
    }

    public static void cancelAll() {
        new Handler(Looper.getMainLooper()).post(() -> {
            for (Request request : PENDING.values()) {
                if (request.job != null) {
                    request.job.cancel();
                }
                request.finish(CANCELLED);
            }
        });
    }

    public static boolean save(Context context, String target, byte[] bytes) {
        return SafeSave.save(new Chosen(context, target), bytes, context.getCacheDir());
    }

    public static void discard(Context context, String target) {
        SafeSave.discard(new Chosen(context, target));
    }

    private static final class Chosen implements SafeSave.Document {
        private final ContentResolver resolver;
        private final Uri uri;

        Chosen(Context context, String target) {
            resolver = context.getContentResolver();
            uri = Uri.parse(target);
        }

        @Override
        public long size() {
            String[] columns = {DocumentsContract.Document.COLUMN_SIZE};
            try (Cursor cursor = resolver.query(uri, columns, null, null, null)) {
                if (cursor == null || !cursor.moveToFirst()) {
                    return -1;
                }
                int column = cursor.getColumnIndex(DocumentsContract.Document.COLUMN_SIZE);
                return column < 0 || cursor.isNull(column) ? -1 : cursor.getLong(column);
            } catch (RuntimeException error) {
                return -1;
            }
        }

        @Override
        public InputStream read() throws IOException {
            return resolver.openInputStream(uri);
        }

        @Override
        public OutputStream rewrite() throws IOException {
            return resolver.openOutputStream(uri, "wt");
        }

        @Override
        public void delete() {
            try {
                DocumentsContract.deleteDocument(resolver, uri);
            } catch (IOException | RuntimeException ignored) {
                return;
            }
        }
    }

    private static final class FileAdapter extends PrintDocumentAdapter {
        private final String path;
        private final String name;
        private final Request request;

        FileAdapter(String path, String name, Request request) {
            this.path = path;
            this.name = name;
            this.request = request;
        }

        @Override
        public void onLayout(
                PrintAttributes oldAttributes,
                PrintAttributes newAttributes,
                CancellationSignal cancellation,
                LayoutResultCallback callback,
                Bundle extras) {
            if (cancellation.isCanceled()) {
                callback.onLayoutCancelled();
                return;
            }
            PrintDocumentInfo info = new PrintDocumentInfo.Builder(name)
                    .setContentType(PrintDocumentInfo.CONTENT_TYPE_DOCUMENT)
                    .setPageCount(PrintDocumentInfo.PAGE_COUNT_UNKNOWN)
                    .build();
            callback.onLayoutFinished(info, !newAttributes.equals(oldAttributes));
        }

        @Override
        public void onWrite(
                PageRange[] pages,
                ParcelFileDescriptor destination,
                CancellationSignal cancellation,
                WriteResultCallback callback) {
            new Thread(() -> {
                        try (InputStream in = new FileInputStream(path);
                                OutputStream out = new FileOutputStream(destination.getFileDescriptor())) {
                            byte[] buffer = new byte[65536];
                            int read;
                            while ((read = in.read(buffer)) > 0 && !cancellation.isCanceled()) {
                                out.write(buffer, 0, read);
                            }
                            if (cancellation.isCanceled()) {
                                callback.onWriteCancelled();
                            } else {
                                callback.onWriteFinished(new PageRange[] {PageRange.ALL_PAGES});
                            }
                        } catch (IOException error) {
                            callback.onWriteFailed(null);
                        }
                    })
                    .start();
        }

        @Override
        public void onFinish() {
            int state = request.job == null
                    ? PrintJobInfo.STATE_CREATED
                    : request.job.getInfo().getState();
            if (state == PrintJobInfo.STATE_CREATED || state == PrintJobInfo.STATE_CANCELED) {
                request.finish(CANCELLED);
            } else if (state == PrintJobInfo.STATE_FAILED) {
                request.finish(FAILED);
            } else {
                request.finish(OK);
            }
        }
    }
}
