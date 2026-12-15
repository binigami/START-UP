"""CLI entry for document fixtures, run in an isolated audit subprocess."""
if __name__ == "__main__":
    from backend.workers.audit_documents import main
    main()
