package android.print;

import android.content.Context;
import android.os.Bundle;
import android.os.CancellationSignal;
import android.os.Handler;
import android.os.Looper;
import android.os.ParcelFileDescriptor;
import android.webkit.RenderProcessGoneDetail;
import android.webkit.WebView;
import android.webkit.WebViewClient;
import java.io.File;
import java.io.IOException;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.TimeUnit;

public final class NshPdfHtml {
    private static final int OK = 0;
    private static final int FAILED = 2;
    private static final int TIMEOUT = 5;

    private final CountDownLatch done = new CountDownLatch(1);
    private volatile int result = FAILED;
    private WebView view;

    private NshPdfHtml() {}

    public static int convert(
            Context context, String html, String baseUrl, int marginMils, String path, long timeoutMillis) {
        NshPdfHtml job = new NshPdfHtml();
        Handler main = new Handler(Looper.getMainLooper());
        main.post(() -> job.load(context, html, baseUrl, marginMils, path));
        try {
            return job.done.await(timeoutMillis, TimeUnit.MILLISECONDS) ? job.result : TIMEOUT;
        } catch (InterruptedException error) {
            Thread.currentThread().interrupt();
            return FAILED;
        } finally {
            main.post(job::destroy);
        }
    }

    private void load(Context context, String html, String baseUrl, int marginMils, String path) {
        try {
            view = new WebView(context);
            view.getSettings().setJavaScriptEnabled(false);
            view.setWebViewClient(new WebViewClient() {
                private boolean started;

                @Override
                public void onPageFinished(WebView page, String url) {
                    if (!started) {
                        started = true;
                        write(marginMils, path);
                    }
                }

                @Override
                public boolean onRenderProcessGone(WebView page, RenderProcessGoneDetail detail) {
                    finish(FAILED);
                    return true;
                }
            });
            view.loadDataWithBaseURL(baseUrl, html, "text/html", "utf-8", null);
        } catch (RuntimeException error) {
            finish(FAILED);
        }
    }

    private void write(int marginMils, String path) {
        if (view == null) {
            return;
        }
        PrintAttributes attributes = new PrintAttributes.Builder()
                .setMediaSize(PrintAttributes.MediaSize.ISO_A4)
                .setResolution(new PrintAttributes.Resolution("pdf", "pdf", 600, 600))
                .setMinMargins(new PrintAttributes.Margins(marginMils, marginMils, marginMils, marginMils))
                .build();
        PrintDocumentAdapter adapter = view.createPrintDocumentAdapter("document");
        adapter.onStart();
        adapter.onLayout(
                null,
                attributes,
                new CancellationSignal(),
                new PrintDocumentAdapter.LayoutResultCallback() {
                    @Override
                    public void onLayoutFinished(PrintDocumentInfo info, boolean changed) {
                        writeTo(adapter, path);
                    }

                    @Override
                    public void onLayoutFailed(CharSequence error) {
                        finish(FAILED);
                    }
                },
                new Bundle());
    }

    private void writeTo(PrintDocumentAdapter adapter, String path) {
        final ParcelFileDescriptor out;
        try {
            out = ParcelFileDescriptor.open(
                    new File(path),
                    ParcelFileDescriptor.MODE_READ_WRITE
                            | ParcelFileDescriptor.MODE_CREATE
                            | ParcelFileDescriptor.MODE_TRUNCATE);
        } catch (IOException error) {
            finish(FAILED);
            return;
        }
        adapter.onWrite(
                new PageRange[] {PageRange.ALL_PAGES},
                out,
                new CancellationSignal(),
                new PrintDocumentAdapter.WriteResultCallback() {
                    @Override
                    public void onWriteFinished(PageRange[] pages) {
                        close(out);
                        adapter.onFinish();
                        finish(OK);
                    }

                    @Override
                    public void onWriteFailed(CharSequence error) {
                        close(out);
                        adapter.onFinish();
                        finish(FAILED);
                    }
                });
    }

    private static void close(ParcelFileDescriptor out) {
        try {
            out.close();
        } catch (IOException ignored) {
            return;
        }
    }

    private void finish(int code) {
        if (done.getCount() == 0) {
            return;
        }
        result = code;
        done.countDown();
    }

    private void destroy() {
        if (view != null) {
            view.destroy();
            view = null;
        }
    }
}
